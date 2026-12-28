// SPDX-License-Identifier: MIT
//! Annotations as lines in their planes (mitcad#7236): what a STEP AP242
//! file has as an annotation's picture, for programs that show no data. The
//! lines are those the application draws (`app/view/MeasurementDrawing.cpp`)
//! of the `annotations` query's `drawing` and `label`, face on at the
//! design's own text height: the extension and dimension lines, the arcs,
//! the terminators' outlines, and the texts in single-line lettering. The
//! application's own lettering is a replaceable file it loads at run time
//! (its licence), so it is not built in here.

use std::sync::LazyLock;

use mitcad_vec3::{add, add_scaled, cross, distance, dot, scale, sub, unit};
use serde_json::Value;

use mitcad_model::datum::Vec3;
use mitcad_model::sketch::fonts::{FontData, SINGLE_LINE_FONT, bundled};
use mitcad_model::step_annotations::FilePicture;

/// In text heights, as the application has them.
const ARROW: f64 = 1.0;
/// An arrowhead's half width against its length: tan 15 degrees.
const ARROW_TAN: f64 = 0.267_949_192_431_122_7;
const GAP: f64 = 0.25;
const PAD: f64 = 0.3;
const EXTENSION_GAP: f64 = 0.5;
const BEYOND: f64 = 0.8;
const MARK: f64 = 0.5;
const DOT: f64 = 0.22;
const CELL: f64 = 2.0;
const CELL_PAD: f64 = 0.5;
const PITCH: f64 = 1.6;
const SYMBOL: f64 = 0.6;
const STACK: f64 = 0.72;
const STACK_GAP: f64 = 0.4;
const ABOVE: f64 = 0.4;
/// The segments of a dot's circle and of a quarter turn of a symbol's.
const DOT_SEGMENTS: usize = 16;
const CIRCLE_SEGMENTS: usize = 32;
/// The segments of a curved piece of a letter's outline.
const CURVE_SEGMENTS: usize = 4;

/// The font of the characters the single-line one lacks.
static OTHER: LazyLock<Option<FontData>> = LazyLock::new(|| {
    FontData::from_bytes(mitcad_model_drawing::svg_image::droid_sans().to_vec(), 0).ok()
});

/// A text's lines from its baseline's start, and how far the next one
/// starts, for capitals `height` high: the bundled single-line font's
/// strokes, own strokes for the symbols it lacks ([`symbol`]) and the
/// outlines of another bundled font for other letters.
fn lettering(text: &str, height: f64) -> (Vec<Vec<[f64; 2]>>, f64) {
    let Some(font) = bundled(SINGLE_LINE_FONT) else {
        return (Vec::new(), 0.0);
    };
    let shaped = font.shape(text, false);
    let mut lines = Vec::new();
    let mut pen = 0.0;
    for (k, c) in text.chars().enumerate() {
        if let Some((strokes, advance)) = symbol(c) {
            lines.extend(strokes.into_iter().map(|line| {
                line.into_iter()
                    .map(|[x, y]| [pen + x * height, y * height])
                    .collect()
            }));
            pen += advance * height;
            continue;
        }
        let missing = shaped.ids.get(k).is_some_and(|ids| ids.contains(&0));
        let other = OTHER
            .as_ref()
            .filter(|_| missing)
            .map(|font| font.shape(c.encode_utf8(&mut [0; 4]), false).glyphs);
        let (glyph, capitals) = match &other {
            Some(glyphs) => (glyphs.glyphs.first(), glyphs.cap_height),
            None => (shaped.glyphs.glyphs.get(k), shaped.glyphs.cap_height),
        };
        let Some(glyph) = glyph.filter(|_| capitals > 0.0) else {
            continue;
        };
        let size = height / capitals;
        for contour in &glyph.contours {
            let line = flattened(contour);
            if line.len() > 1 {
                lines.push(
                    line.into_iter()
                        .map(|[x, y]| [pen + x * size, y * size])
                        .collect(),
                );
            }
        }
        pen += glyph.advance * size;
    }
    (lines, pen)
}

/// A contour's points; a stroke drawn there and back, as a single-line
/// font has it, once.
fn flattened(contour: &[Vec<[f64; 2]>]) -> Vec<[f64; 2]> {
    let mut line: Vec<[f64; 2]> = Vec::new();
    for piece in contour {
        let Some(start) = piece.first() else {
            continue;
        };
        if line.is_empty() {
            line.push(*start);
        }
        let steps = if piece.len() > 2 { CURVE_SEGMENTS } else { 1 };
        for step in 1..=steps {
            line.push(on_piece(piece, step as f64 / steps as f64));
        }
    }
    let near = |a: &[f64; 2], b: &[f64; 2]| (a[0] - b[0]).abs() + (a[1] - b[1]).abs() < 1e-9;
    if line.len() % 2 == 1 && line.iter().zip(line.iter().rev()).all(|(a, b)| near(a, b)) {
        line.truncate(line.len() / 2 + 1);
    }
    line
}

/// A symbol of technical drawings in strokes, for capitals 1 high, and its
/// advance: a depth, a counterbore, a countersink and a material
/// condition's circled letter. None for other characters.
fn symbol(c: char) -> Option<(Vec<Vec<[f64; 2]>>, f64)> {
    let circled = |letter: &str| {
        let mut lines = vec![
            (0..=CIRCLE_SEGMENTS)
                .map(|i| {
                    let t = std::f64::consts::TAU * i as f64 / CIRCLE_SEGMENTS as f64;
                    [0.7 + 0.65 * t.cos(), 0.5 + 0.65 * t.sin()]
                })
                .collect(),
        ];
        let (letter, width) = lettering(letter, STACK);
        lines.extend(letter.into_iter().map(|line| {
            line.into_iter()
                .map(|[x, y]| [0.7 - width / 2.0 + x, 0.5 - STACK / 2.0 + y])
                .collect::<Vec<_>>()
        }));
        (lines, 1.4)
    };
    Some(match c {
        '\u{21a7}' => (
            vec![
                vec![[0.1, 0.0], [0.9, 0.0]],
                vec![[0.5, 1.0], [0.5, 0.0]],
                vec![[0.12, 0.38], [0.5, 0.0], [0.88, 0.38]],
            ],
            1.0,
        ),
        '\u{2334}' => (
            vec![vec![[0.1, 0.7], [0.1, 0.0], [1.0, 0.0], [1.0, 0.7]]],
            1.1,
        ),
        '\u{2335}' => (vec![vec![[0.1, 0.8], [0.55, 0.0], [1.0, 0.8]]], 1.1),
        '\u{24c2}' => circled("M"),
        '\u{24c1}' => circled("L"),
        _ => return None,
    })
}

/// A point of a Bézier piece of any degree.
fn on_piece(piece: &[[f64; 2]], t: f64) -> [f64; 2] {
    let mut points = piece.to_vec();
    while points.len() > 1 {
        points = points
            .windows(2)
            .map(|pair| std::array::from_fn(|i| pair[0][i] * (1.0 - t) + pair[1][i] * t))
            .collect();
    }
    points[0]
}

fn width(text: &str, height: f64) -> f64 {
    lettering(text, height).1
}

/// The lines of a picture as they are drawn: the text's frame (its point,
/// along and up) and its height.
struct Pen {
    at: Vec3,
    x: Vec3,
    y: Vec3,
    h: f64,
    lines: Vec<Vec<Vec3>>,
}

impl Pen {
    fn point(&self, [x, y]: [f64; 2]) -> Vec3 {
        add_scaled(add_scaled(self.at, self.x, x), self.y, y)
    }

    fn line(&mut self, points: &[[f64; 2]]) {
        let line = points.iter().map(|p| self.point(*p)).collect();
        self.lines.push(line);
    }

    /// A text from `at` on its baseline; returns its width.
    fn text(&mut self, at: [f64; 2], text: &str, height: f64) -> f64 {
        let (lines, width) = lettering(text, height);
        for line in lines {
            let placed: Vec<[f64; 2]> = line.iter().map(|p| [at[0] + p[0], at[1] + p[1]]).collect();
            self.line(&placed);
        }
        width
    }

    fn rectangle(&mut self, left: f64, top: f64, width: f64, height: f64) {
        self.line(&[
            [left, top],
            [left + width, top],
            [left + width, top - height],
            [left, top - height],
            [left, top],
        ]);
    }

    fn arc(&mut self, center: [f64; 2], radius: [f64; 2], from: f64, sweep: f64) {
        let points: Vec<[f64; 2]> = (0..=CIRCLE_SEGMENTS)
            .map(|i| {
                let t = from + sweep * i as f64 / CIRCLE_SEGMENTS as f64;
                [
                    center[0] + radius[0] * t.cos(),
                    center[1] + radius[1] * t.sin(),
                ]
            })
            .collect();
        self.line(&points);
    }

    fn circle(&mut self, center: [f64; 2], radius: f64) {
        self.arc(center, [radius; 2], 0.0, std::f64::consts::TAU);
    }

    /// An ISO 1101 characteristic's symbol about `r` from `c` each way, as
    /// the application draws it in lines; false for a key without one.
    fn characteristic(&mut self, key: &str, c: [f64; 2], r: f64) -> bool {
        let at = |x: f64, y: f64| [c[0] + x * r, c[1] + y * r];
        // 60° slopes, as ISO 1101 draws the inclined strokes.
        let (dx, dy) = (0.5, 0.866);
        match key {
            "straightness" => self.line(&[at(-1.0, 0.0), at(1.0, 0.0)]),
            "flatness" => self.line(&[
                at(-1.0, -0.45),
                at(0.55, -0.45),
                at(1.0, 0.45),
                at(-0.55, 0.45),
                at(-1.0, -0.45),
            ]),
            "circularity" => self.circle(c, 0.8 * r),
            "cylindricity" => {
                self.circle(c, 0.55 * r);
                for side in [-1.0, 1.0] {
                    let (ox, oy) = (side * 0.55 * dy, -side * 0.55 * dx);
                    self.line(&[at(ox - dx, oy - dy), at(ox + dx, oy + dy)]);
                }
            }
            "line_profile" | "surface_profile" => {
                self.arc(at(0.0, -0.4), [0.9 * r, 0.9 * r], 0.0, std::f64::consts::PI);
                if key == "surface_profile" {
                    self.line(&[at(-0.9, -0.4), at(0.9, -0.4)]);
                }
            }
            "parallelism" => {
                for ox in [-0.35, 0.35] {
                    self.line(&[at(ox - dx, -dy), at(ox + dx, dy)]);
                }
            }
            "perpendicularity" => {
                self.line(&[at(0.0, 1.0), at(0.0, -0.9)]);
                self.line(&[at(-0.9, -0.9), at(0.9, -0.9)]);
            }
            "angularity" => {
                self.line(&[at(0.9, -0.9), at(-0.9, -0.9), at(0.9, -0.9 + 1.8 * 0.577)])
            }
            "position" => {
                self.circle(c, 0.6 * r);
                self.line(&[at(-1.0, 0.0), at(1.0, 0.0)]);
                self.line(&[at(0.0, 1.0), at(0.0, -1.0)]);
            }
            "concentricity" => {
                self.circle(c, 0.85 * r);
                self.circle(c, 0.45 * r);
            }
            "symmetry" => {
                self.line(&[at(-1.0, 0.0), at(1.0, 0.0)]);
                self.line(&[at(-0.6, 0.5), at(0.6, 0.5)]);
                self.line(&[at(-0.6, -0.5), at(0.6, -0.5)]);
            }
            "circular_runout" => self.symbol_arrow(at(-0.6, -0.8), at(0.5, 0.9), r),
            "total_runout" => {
                self.symbol_arrow(at(-0.8, -0.8), at(0.1, 0.9), r);
                self.symbol_arrow(at(0.0, -0.8), at(0.9, 0.9), r);
                self.line(&[at(-1.0, -0.8), at(0.2, -0.8)]);
            }
            _ => return false,
        }
        true
    }

    fn symbol_arrow(&mut self, from: [f64; 2], tip: [f64; 2], r: f64) {
        let (dx, dy) = (tip[0] - from[0], tip[1] - from[1]);
        let n = dx.hypot(dy);
        let (ux, uy) = (dx / n, dy / n);
        let (length, half) = (0.55 * r, 0.22 * r);
        let back = [tip[0] - ux * length, tip[1] - uy * length];
        self.line(&[from, tip]);
        self.line(&[
            tip,
            [back[0] - uy * half, back[1] + ux * half],
            [back[0] + uy * half, back[1] - ux * half],
            tip,
        ]);
    }

    /// A frame's cells in a row from `left`, `top`; its characteristic's
    /// symbol in the first.
    fn cells(&mut self, cells: &[String], key: &str, left: f64, top: f64) {
        let h = self.h;
        let widths = cell_widths(cells, h);
        let mut x = left;
        for (i, (cell, width)) in cells.iter().zip(&widths).enumerate() {
            self.rectangle(x, top, *width, CELL * h);
            let middle = [x + width / 2.0, top - CELL * h / 2.0];
            if i > 0 || !self.characteristic(key, middle, SYMBOL * h) {
                let words = self::width(cell, h);
                self.text([middle[0] - words / 2.0, middle[1] - h / 2.0], cell, h);
            }
            x += width;
        }
    }
}

/// The widths of a frame's cells: the symbol's a square, the others round
/// their words.
fn cell_widths(cells: &[String], h: f64) -> Vec<f64> {
    cells
        .iter()
        .enumerate()
        .map(|(i, cell)| {
            if i == 0 {
                CELL * h
            } else {
                (width(cell, h) + 2.0 * CELL_PAD * h).max(CELL * h)
            }
        })
        .collect()
}

fn vector(value: &Value) -> Option<Vec3> {
    match value.as_array()?.as_slice() {
        [x, y, z] => Some([x.as_f64()?, y.as_f64()?, z.as_f64()?]),
        _ => None,
    }
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|all| {
            all.iter()
                .filter_map(|s| s.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

fn segments(value: &Value) -> Vec<[Vec3; 2]> {
    value
        .as_array()
        .map(|all| {
            all.iter()
                .filter_map(|s| Some([vector(&s[0])?, vector(&s[1])?]))
                .collect()
        })
        .unwrap_or_default()
}

fn text_of<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}

/// What stands with an annotation's text: the lines of the callout a frame
/// stands under, and the cells of the frames under a leader's text.
#[derive(Debug, Default)]
pub(super) struct Beside {
    pub over: Vec<String>,
    pub under: Vec<Vec<String>>,
}

/// The picture of an annotation as the `annotations` query gives it
/// (`value`, its `drawing` in the design's coordinates); none for one that
/// is not drawn.
pub(super) fn picture(value: &Value, beside: &Beside) -> Option<FilePicture> {
    let drawing = value.get("drawing")?;
    let label = &value["label"];
    let plane = &drawing["plane"];
    let h = drawing["text_height"].as_f64().filter(|h| *h > 0.0)?;
    let at = vector(&drawing["text"]["at"])?;
    let x = vector(&drawing["text"]["direction"]).and_then(unit)?;
    let y = vector(&drawing["text"]["up"]).and_then(unit)?;
    let normal = vector(&plane["normal"])
        .and_then(unit)
        .or_else(|| unit(cross(x, y)))?;
    let plane_x = vector(&plane["x"]).and_then(unit).unwrap_or(x);
    let plane_y = vector(&plane["y"]).and_then(unit).unwrap_or(y);
    let mut pen = Pen {
        at,
        x,
        y,
        h,
        lines: Vec::new(),
    };
    let kind = text_of(value, "kind");
    let align = text_of(drawing, "align");
    let leader = matches!(
        kind,
        "note" | "datum" | "frame" | "hole_callout" | "material" | "process_note"
    );

    for [p, q] in segments(&drawing["extension_lines"]) {
        let length = distance(p, q);
        let Some(u) = unit(sub(q, p)) else {
            continue;
        };
        let gap = (EXTENSION_GAP * h).min(length / 2.0);
        pen.lines
            .push(vec![add_scaled(p, u, gap), add_scaled(q, u, BEYOND * h)]);
    }
    let dimension_lines = segments(&drawing["dimension_lines"]);
    for [p, q] in &dimension_lines {
        if distance(*p, *q) > 0.0 {
            pen.lines.push(vec![*p, *q]);
        }
    }
    for arc in drawing["arcs"].as_array().into_iter().flatten() {
        if let Some(points) = arc_points(arc) {
            pen.lines.push(points);
        }
    }
    let mut arrows: Vec<[Vec3; 2]> = drawing["arrows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| Some([vector(&a["tip"])?, unit(vector(&a["direction"])?)?]))
        .collect();
    // A length too short for its arrows inside has them outside, pointing
    // in, with a tail each.
    let length = !leader && !matches!(kind, "angle" | "radius" | "diameter");
    if length
        && arrows.len() == 2
        && let Some([from, to]) = dimension_lines.first().copied()
        && distance(from, to) < 2.5 * ARROW * h
        && let Some(u) = unit(sub(to, from))
    {
        let tail = 2.0 * ARROW * h;
        pen.lines.push(vec![add_scaled(from, u, -tail), from]);
        pen.lines.push(vec![to, add_scaled(to, u, tail)]);
        for arrow in &mut arrows {
            arrow[1] = scale(arrow[1], -1.0);
        }
    }
    for [tip, direction] in &arrows {
        if let Some(outline) =
            terminator(*tip, *direction, normal, h, text_of(drawing, "terminator"))
        {
            pen.lines.push(outline);
        }
    }
    if let Some(center) = vector(&drawing["center"]) {
        for arm in [plane_x, plane_y] {
            pen.lines.push(vec![
                add_scaled(center, arm, -MARK * h),
                add_scaled(center, arm, MARK * h),
            ]);
        }
    }

    let frame = strings(&label["frame"]);
    let lines = strings(&label["lines"]);
    let led = kind == "diameter" && matches!(align, "start" | "end");
    if !frame.is_empty() {
        write_frame(&mut pen, value, &frame, align, beside);
    } else if let Some(letter) = label["datum"].as_str() {
        // The square on its stem: the middle of the side it comes to.
        let side = (width(letter, h) + 2.0 * CELL_PAD * h).max(CELL * h);
        let mut middle = [0.0, 0.0];
        if let Some([end, foot]) = dimension_lines.first()
            && let Some(u) = unit(sub(*end, *foot))
        {
            let (along, up) = (dot(u, x), dot(u, y));
            middle = if up.abs() / (CELL * h) >= along.abs() / side {
                [0.0, CELL * h / 2.0 * up.signum()]
            } else {
                [side / 2.0 * along.signum(), 0.0]
            };
        }
        pen.rectangle(
            middle[0] - side / 2.0,
            middle[1] + CELL * h / 2.0,
            side,
            CELL * h,
        );
        let words = width(letter, h);
        pen.text([middle[0] - words / 2.0, middle[1] - h / 2.0], letter, h);
    } else if leader || led {
        let lines = if lines.is_empty() {
            vec![text_of(label, "text").to_owned()]
        } else {
            lines
        };
        write_lines(&mut pen, &lines, align == "end", beside);
    } else {
        write_value(&mut pen, label);
    }
    Some(FilePicture {
        origin: at,
        normal,
        x: plane_x,
        lines: pen.lines.into_iter().filter(|l| l.len() > 1).collect(),
    })
}

fn arc_points(arc: &Value) -> Option<Vec<Vec3>> {
    let center = vector(&arc["center"])?;
    let radius = arc["radius"].as_f64()?;
    let from = unit(vector(&arc["from"])?)?;
    let to = unit(vector(&arc["to"])?)?;
    let across = cross(unit(vector(&arc["normal"])?)?, from);
    let angle = dot(from, to).clamp(-1.0, 1.0).acos();
    let steps = ((angle / 5.0_f64.to_radians()).ceil() as usize).max(8);
    Some(
        (0..=steps)
            .map(|i| {
                let t = angle * i as f64 / steps as f64;
                let ray = add(scale(from, t.cos()), scale(across, t.sin()));
                add_scaled(center, ray, radius)
            })
            .collect(),
    )
}

/// A terminator's outline in the annotation's plane: an arrowhead, a datum
/// label's triangle or a leader's dot.
fn terminator(tip: Vec3, direction: Vec3, normal: Vec3, h: f64, kind: &str) -> Option<Vec<Vec3>> {
    let side = unit(cross(normal, direction))?;
    let length = ARROW * h;
    Some(match kind {
        "datum" => {
            let half = length / 3.0_f64.sqrt();
            let top = add_scaled(tip, direction, -length);
            vec![
                top,
                add_scaled(tip, side, half),
                add_scaled(tip, side, -half),
                top,
            ]
        }
        "dot" => (0..=DOT_SEGMENTS)
            .map(|i| {
                let t = std::f64::consts::TAU * i as f64 / DOT_SEGMENTS as f64;
                let ray = add(scale(direction, t.cos()), scale(side, t.sin()));
                add_scaled(tip, ray, DOT * h)
            })
            .collect(),
        _ => {
            let back = add_scaled(tip, direction, -length);
            vec![
                tip,
                add_scaled(back, side, length * ARROW_TAN),
                add_scaled(back, side, -length * ARROW_TAN),
                tip,
            ]
        }
    })
}

fn widest(lines: &[String], h: f64) -> f64 {
    lines.iter().map(|l| width(l, h)).fold(0.0, f64::max)
}

/// A feature control frame's cells: at its leader's end, under a
/// dimension's line, or below a callout's lines.
fn write_frame(pen: &mut Pen, value: &Value, cells: &[String], align: &str, beside: &Beside) {
    let h = pen.h;
    let drawing = &value["drawing"];
    let total: f64 = cell_widths(cells, h).iter().sum();
    let away = (GAP + PAD) * h;
    let under = drawing["under_lines"].as_f64().unwrap_or(0.0);
    let (left, top) = if drawing.get("attached").is_some() && under > 0.0 {
        let block = total.max(widest(&beside.over, h));
        (
            if align == "end" { -away - block } else { away },
            -((under - 0.5) * PITCH + GAP) * h,
        )
    } else if drawing.get("attached").is_some() {
        (-total / 2.0, -GAP * h)
    } else if align == "end" {
        (-total, CELL * h / 2.0)
    } else {
        (0.0, CELL * h / 2.0)
    };
    let key = text_of(&value["frame"], "characteristic").to_owned();
    pen.cells(cells, &key, left, top);
}

/// A leader's lines of text, flush left with the frames under them.
fn write_lines(pen: &mut Pen, lines: &[String], right: bool, beside: &Beside) {
    let h = pen.h;
    let away = (GAP + PAD) * h;
    let block = beside
        .under
        .iter()
        .map(|cells| cell_widths(cells, h).iter().sum())
        .fold(widest(lines, h), f64::max);
    let left = if right { -away - block } else { away };
    if right && let Some(first) = lines.first() {
        // The landing runs on to the first line's end.
        let more = width(first, h) - block;
        if more < -1e-9 {
            pen.line(&[[0.0, 0.0], [more, 0.0]]);
        }
    }
    let mut baseline = -0.5 * h;
    for line in lines {
        pen.text([left, baseline], line, h);
        baseline -= PITCH * h;
    }
}

/// A dimension's value above its line: the value, its deviations stacked
/// after it, and its own text.
fn write_value(pen: &mut Pen, label: &Value) {
    let h = pen.h;
    let (main, after) = (text_of(label, "main"), text_of(label, "after"));
    let (upper, lower) = (text_of(label, "upper"), text_of(label, "lower"));
    let stacked = !upper.is_empty() || !lower.is_empty();
    let brackets = stacked && label["brackets"].as_bool() == Some(true);
    let space = width(" ", h);
    let main_width = width(main, h);
    let small = STACK * h;
    let stack_width = width(upper, small).max(width(lower, small));
    let bracket = if brackets { width("(", h) } else { 0.0 };
    let lead = if main_width > 0.0 { space } else { 0.0 };
    let mut total = main_width;
    let mut height = h;
    let stack = (2.0 * STACK + STACK_GAP) * h;
    if stacked {
        total += lead + stack_width + 2.0 * bracket;
        height = height.max(stack);
    }
    if !after.is_empty() {
        total += space + width(after, h);
    }
    let baseline = ABOVE * h + (height - h) / 2.0;
    let mut x = -total / 2.0;
    x += pen.text([x, baseline], main, h);
    if stacked {
        let low = ABOVE * h + (height - stack) / 2.0;
        x += lead;
        if brackets {
            x += pen.text([x, baseline], "(", h);
        }
        pen.text([x, low + stack - small], upper, small);
        pen.text([x, low], lower, small);
        x += stack_width;
        if brackets {
            x += pen.text([x, baseline], ")", h);
        }
    }
    if !after.is_empty() {
        pen.text([x + space, baseline], after, h);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn length(label: Value, to: f64) -> Value {
        json!({"kind": "distance", "label": label, "drawing": {
            "plane": {"origin": [0, 0, 5], "x": [1, 0, 0], "y": [0, 1, 0], "normal": [0, 0, 1]},
            "extension_lines": [[[0, 0, 5], [0, 10, 5]], [[to, 0, 5], [to, 10, 5]]],
            "dimension_lines": [[[0, 10, 5], [to, 10, 5]]],
            "arcs": [],
            "arrows": [{"tip": [0, 10, 5], "direction": [-1, 0, 0]},
                       {"tip": [to, 10, 5], "direction": [1, 0, 0]}],
            "text": {"at": [to / 2.0, 10, 5], "direction": [1, 0, 0], "up": [0, 1, 0]},
            "text_height": 2.5}})
    }

    /// The box of a picture's lines from the `skip`th on.
    fn bounds(picture: &FilePicture, skip: usize) -> [[f64; 3]; 2] {
        let mut out = [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]];
        for p in picture.lines[skip..].iter().flatten() {
            for i in 0..3 {
                out[0][i] = out[0][i].min(p[i]);
                out[1][i] = out[1][i].max(p[i]);
            }
        }
        out
    }

    #[test]
    fn a_length_has_its_lines_arrowheads_and_text_in_its_plane() {
        let value = length(json!({"text": "40", "main": "40"}), 40.0);
        let picture = picture(&value, &Beside::default()).unwrap();
        // Two extension lines, half a text height off the points and 0.8
        // past the dimension line; the line; two closed arrowheads.
        assert_eq!(picture.lines[0], [[0.0, 1.25, 5.0], [0.0, 12.0, 5.0]]);
        assert_eq!(picture.lines[2], [[0.0, 10.0, 5.0], [40.0, 10.0, 5.0]]);
        for (head, tip) in [(3, 0.0), (4, 40.0)] {
            let head = &picture.lines[head];
            assert_eq!(head.len(), 4);
            assert_eq!(head[0], [tip, 10.0, 5.0]);
            assert_eq!(head[0], head[3]);
        }
        // The text above the line, in the middle, 2.5 mm high.
        let [low, high] = bounds(&picture, 5);
        assert!((low[1] - 11.0).abs() < 0.3, "{low:?}");
        assert!((high[1] - 13.5).abs() < 0.3, "{high:?}");
        assert!((low[0] + high[0] - 40.0).abs() < 0.6, "{low:?} {high:?}");
        assert!(picture.lines.iter().flatten().all(|p| p[2] == 5.0));
        assert_eq!(picture.normal, [0.0, 0.0, 1.0]);
    }

    #[test]
    fn a_short_length_has_its_arrows_outside() {
        let value = length(json!({"text": "3", "main": "3"}), 3.0);
        let picture = picture(&value, &Beside::default()).unwrap();
        assert_eq!(picture.lines[3], [[-5.0, 10.0, 5.0], [0.0, 10.0, 5.0]]);
        assert_eq!(picture.lines[4], [[3.0, 10.0, 5.0], [8.0, 10.0, 5.0]]);
        // Pointing in: the head at 0 lies outside.
        assert!(picture.lines[5].iter().all(|p| p[0] <= 1e-9));
    }

    #[test]
    fn deviations_are_stacked_after_the_value() {
        let plain = picture(
            &length(json!({"text": "40", "main": "40"}), 40.0),
            &Beside::default(),
        )
        .unwrap();
        let value = length(
            json!({"text": "40 +0.2/-0.1", "main": "40", "upper": "+0.2", "lower": "-0.1",
                   "brackets": false}),
            40.0,
        );
        let stacked = picture(&value, &Beside::default()).unwrap();
        assert!(stacked.lines.len() > plain.lines.len());
        let ([low, high], [_, plain_high]) = (bounds(&stacked, 5), bounds(&plain, 5));
        assert!(high[1] > plain_high[1] + 1.0);
        assert!((low[1] - 11.0).abs() < 0.3);
    }

    #[test]
    fn a_frame_has_a_cell_each_and_its_symbol_in_lines() {
        let value = json!({"kind": "frame", "frame": {"characteristic": "position"},
            "label": {"text": "", "frame": ["⌖", "Ø0.1 Ⓜ", "A", "B"]},
            "drawing": {
                "plane": {"origin": [0, 0, 0], "x": [1, 0, 0], "y": [0, 0, 1], "normal": [0, -1, 0]},
                "extension_lines": [], "dimension_lines": [], "arcs": [], "arrows": [],
                "text": {"at": [0, 0, 0], "direction": [1, 0, 0], "up": [0, 0, 1]},
                "text_height": 2.0, "attached": "Distance1"}});
        let picture = picture(&value, &Beside::default()).unwrap();
        let [low, high] = bounds(&picture, 0);
        // Centred under the line, four heights of cells below it.
        assert!((low[0] + high[0]).abs() < 1e-9);
        assert!((high[2] + 0.5).abs() < 1e-9 && (low[2] + 4.5).abs() < 1e-9);
        // The symbol: a circle and its two lines after the first cell's box.
        assert_eq!(picture.lines[1].len(), CIRCLE_SEGMENTS + 1);
        assert_eq!((picture.lines[2].len(), picture.lines[3].len()), (2, 2));
        let boxes = picture
            .lines
            .iter()
            .filter(|l| l.len() == 5 && l[0] == l[4]);
        assert!(boxes.count() >= 4);
    }

    #[test]
    fn every_symbol_the_annotations_write_has_lines() {
        for text in [
            "Ø", "R", "°", "±", "↧", "⌴", "⌵", "Ⓜ", "Ⓛ", "×", "Å", "ž", "Ж",
        ] {
            let (lines, width) = lettering(text, 1.0);
            assert!(!lines.is_empty() && width > 0.1, "{text}");
        }
        // A single-line letter's stroke once, not there and back.
        let (stroke, _) = lettering("l", 1.0);
        assert_eq!(stroke.len(), 1);
        assert_ne!(stroke[0].first(), stroke[0].last());
        let mut pen = Pen {
            at: [0.0; 3],
            x: [1.0, 0.0, 0.0],
            y: [0.0, 1.0, 0.0],
            h: 1.0,
            lines: Vec::new(),
        };
        for characteristic in mitcad_model::Characteristic::ALL {
            let before = pen.lines.len();
            assert!(pen.characteristic(characteristic.key(), [0.0; 2], 1.0));
            assert!(pen.lines.len() > before);
        }
        assert!(!pen.characteristic("roughness", [0.0; 2], 1.0));
    }
}
