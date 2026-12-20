// SPDX-License-Identifier: MIT
//! The pen of the shape description language: a shape's specification
//! bytes drawn as strokes. A byte whose high half is not 0 is a vector:
//! its length (1 to 15 units) and one of 16 directions around a square
//! (0 east, 4 north, 8 west, 12 south; the odd ones half a unit off the
//! axis per unit along it). The others are the special codes:
//!
//! | Code | What it does |
//! |---|---|
//! | 0 | ends the shape |
//! | 1, 2 | pen down, pen up |
//! | 3, 4 | divides, multiplies the lengths after it by the next byte |
//! | 5, 6 | pushes, pops the pen's place |
//! | 7 | draws a subshape: the next byte's (a Unicode font: the next two bytes'; an extended big font after a 0: two bytes, then its place, width and height) |
//! | 8 | moves by the next two bytes (signed) |
//! | 9 | moves by pairs of bytes until (0, 0) |
//! | 10 | an arc by octants: radius, then the start octant and count (the sign: clockwise) |
//! | 11 | an arc of fractions of octants: start and end offsets in 256ths of an octant, radius (two bytes), octants |
//! | 12 | an arc by its chord (two bytes) and bulge (-127 to 127, 127 a half circle) |
//! | 13 | such arcs until (0, 0) |
//! | 14 | the next command only for vertical text |
//!
//! The pen starts down at (0, 0); where it ends is the next shape's start.

use std::f64::consts::FRAC_PI_4;

use super::{FontKind, ShapeFont};
use crate::rect::Rect;

/// A shape drawn, in its font's units.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Glyph {
    /// The strokes, each a polyline of two points or more.
    pub strokes: Vec<Vec<[f64; 2]>>,
    /// Where the pen ends: the next shape's start.
    pub advance: [f64; 2],
}

impl Glyph {
    /// The box of its strokes, None without any.
    pub fn bounds(&self) -> Option<Rect> {
        bounds_of(&self.strokes)
    }
}

/// The box of strokes, None without any.
pub(crate) fn bounds_of(strokes: &[Vec<[f64; 2]>]) -> Option<Rect> {
    let mut points = strokes.iter().flatten();
    let first = *points.next()?;
    let mut rect = Rect::new(first, first);
    for p in points {
        rect.include(*p);
    }
    Some(rect)
}

/// How deep subshapes may call subshapes.
const MAX_DEPTH: usize = 8;
/// How many places the pen's stack holds.
const MAX_STACK: usize = 32;
/// The steps of an arc per octant.
const OCTANT_STEPS: f64 = 4.0;

/// The 16 directions: a unit along the main axis, half a unit across.
const DIRECTIONS: [[f64; 2]; 16] = [
    [1.0, 0.0],
    [1.0, 0.5],
    [1.0, 1.0],
    [0.5, 1.0],
    [0.0, 1.0],
    [-0.5, 1.0],
    [-1.0, 1.0],
    [-1.0, 0.5],
    [-1.0, 0.0],
    [-1.0, -0.5],
    [-1.0, -1.0],
    [-0.5, -1.0],
    [0.0, -1.0],
    [0.5, -1.0],
    [1.0, -1.0],
    [1.0, -0.5],
];

/// One command of a shape's bytes.
#[derive(Debug)]
enum Op {
    Vector(u8, u8),
    End,
    Down,
    Up,
    Divide(u8),
    Multiply(u8),
    Push,
    Pop,
    Sub(u32),
    /// An extended big font's subshape: its number, place, width and
    /// height.
    SubPlaced(u32, i8, i8, u8, u8),
    Move(i8, i8),
    Moves(Vec<(i8, i8)>),
    Octants(u8, i8),
    Fraction(u8, u8, u16, i8),
    Bulge(i8, i8, i8),
    Bulges(Vec<(i8, i8, i8)>),
    VerticalOnly,
}

/// Reads the command at `i`; None at the bytes' end.
fn read_op(bytes: &[u8], i: &mut usize, kind: FontKind) -> Option<Op> {
    let mut next = || {
        let b = bytes.get(*i).copied();
        *i += 1;
        b
    };
    let code = next()?;
    if code >> 4 != 0 {
        return Some(Op::Vector(code >> 4, code & 0x0F));
    }
    let op = match code {
        0 => Op::End,
        1 => Op::Down,
        2 => Op::Up,
        3 => Op::Divide(next()?),
        4 => Op::Multiply(next()?),
        5 => Op::Push,
        6 => Op::Pop,
        7 => match kind {
            FontKind::Unicode => {
                let hi = next()?;
                let lo = next()?;
                Op::Sub(u32::from(u16::from_be_bytes([hi, lo])))
            }
            FontKind::Big => {
                let first = next()?;
                if first == 0 {
                    let hi = next()?;
                    let lo = next()?;
                    let x = next()? as i8;
                    let y = next()? as i8;
                    let w = next()?;
                    let h = next()?;
                    Op::SubPlaced(u32::from(u16::from_be_bytes([hi, lo])), x, y, w, h)
                } else {
                    Op::Sub(u32::from(first))
                }
            }
            FontKind::Shapes => Op::Sub(u32::from(next()?)),
        },
        8 => Op::Move(next()? as i8, next()? as i8),
        9 => {
            let mut moves = Vec::new();
            loop {
                let (dx, dy) = (next()? as i8, next()? as i8);
                if dx == 0 && dy == 0 {
                    break;
                }
                moves.push((dx, dy));
            }
            Op::Moves(moves)
        }
        10 => Op::Octants(next()?, next()? as i8),
        11 => {
            let start = next()?;
            let end = next()?;
            let hi = next()?;
            let lo = next()?;
            Op::Fraction(start, end, u16::from_be_bytes([hi, lo]), next()? as i8)
        }
        12 => Op::Bulge(next()? as i8, next()? as i8, next()? as i8),
        13 => {
            let mut arcs = Vec::new();
            loop {
                let (dx, dy) = (next()? as i8, next()? as i8);
                if dx == 0 && dy == 0 {
                    break;
                }
                arcs.push((dx, dy, next()? as i8));
            }
            Op::Bulges(arcs)
        }
        14 => Op::VerticalOnly,
        // Codes 15 and above with a high half of 0 do not occur; a damaged
        // byte ends the shape.
        _ => Op::End,
    };
    Some(op)
}

/// Draws a shape of a font; None when the font has no such shape.
pub(crate) fn draw(font: &ShapeFont, code: u32, vertical: bool) -> Option<Glyph> {
    let shape = font.shape(code)?;
    let mut pen = Pen {
        font,
        vertical,
        at: [0.0, 0.0],
        down: true,
        scale: 1.0,
        stack: Vec::new(),
        strokes: Vec::new(),
        line: Vec::new(),
    };
    pen.run(&shape.bytes, 0);
    pen.lift();
    Some(Glyph {
        strokes: pen.strokes,
        advance: pen.at,
    })
}

struct Pen<'a> {
    font: &'a ShapeFont,
    vertical: bool,
    at: [f64; 2],
    down: bool,
    scale: f64,
    stack: Vec<[f64; 2]>,
    strokes: Vec<Vec<[f64; 2]>>,
    /// The stroke being drawn.
    line: Vec<[f64; 2]>,
}

impl Pen<'_> {
    fn run(&mut self, bytes: &[u8], depth: usize) {
        let kind = self.font.kind;
        let mut i = 0;
        while let Some(op) = read_op(bytes, &mut i, kind) {
            let op = if matches!(op, Op::VerticalOnly) {
                // The next command, read either way, run only for
                // vertical text.
                let Some(next) = read_op(bytes, &mut i, kind) else {
                    break;
                };
                if !self.vertical {
                    continue;
                }
                next
            } else {
                op
            };
            if !self.exec(op, depth) {
                break;
            }
        }
    }

    /// Runs one command; false when it ends the shape.
    fn exec(&mut self, op: Op, depth: usize) -> bool {
        match op {
            Op::End => return false,
            Op::Vector(len, dir) => {
                let d = DIRECTIONS[usize::from(dir & 0x0F)];
                let l = f64::from(len) * self.scale;
                self.go([self.at[0] + d[0] * l, self.at[1] + d[1] * l]);
            }
            Op::Down => self.down = true,
            Op::Up => {
                self.down = false;
                self.lift();
            }
            Op::Divide(n) => {
                if n != 0 {
                    self.scale /= f64::from(n);
                }
            }
            Op::Multiply(n) => {
                if n != 0 {
                    self.scale *= f64::from(n);
                }
            }
            Op::Push => {
                if self.stack.len() < MAX_STACK {
                    self.stack.push(self.at);
                }
            }
            Op::Pop => {
                if let Some(at) = self.stack.pop() {
                    // The pen goes back without drawing.
                    self.lift();
                    self.at = at;
                }
            }
            Op::Sub(code) => {
                // The subshape goes on with this pen: its place, its state
                // and its scale.
                let font = self.font;
                if depth < MAX_DEPTH
                    && let Some(shape) = font.shape(code)
                {
                    self.run(&shape.bytes, depth + 1);
                }
            }
            Op::SubPlaced(code, x, y, w, h) => self.sub_placed(code, x, y, w, h, depth),
            Op::Move(dx, dy) => self.step(dx, dy),
            Op::Moves(moves) => {
                for (dx, dy) in moves {
                    self.step(dx, dy);
                }
            }
            Op::Octants(radius, octants) => {
                let (ccw, start, count) = octant_byte(octants);
                let r = f64::from(radius) * self.scale;
                let a0 = f64::from(start) * FRAC_PI_4;
                let sweep = f64::from(count) * FRAC_PI_4;
                self.arc(r, a0, if ccw { sweep } else { -sweep });
            }
            Op::Fraction(start_off, end_off, radius, octants) => {
                let (ccw, start, count) = octant_byte(octants);
                let r = f64::from(radius) * self.scale;
                let s = if ccw { 1.0 } else { -1.0 };
                let start = f64::from(start);
                let count = f64::from(count);
                let a0 = (start + s * f64::from(start_off) / 256.0) * FRAC_PI_4;
                // The arc ends in its last octant, `end_off` past that
                // octant's first boundary; at the boundary after it when 0.
                let a1 = if end_off == 0 {
                    (start + s * count) * FRAC_PI_4
                } else {
                    (start + s * (count - 1.0) + s * f64::from(end_off) / 256.0) * FRAC_PI_4
                };
                self.arc(r, a0, a1 - a0);
            }
            Op::Bulge(dx, dy, bulge) => self.bulge(dx, dy, bulge),
            Op::Bulges(arcs) => {
                for (dx, dy, bulge) in arcs {
                    self.bulge(dx, dy, bulge);
                }
            }
            Op::VerticalOnly => {}
        }
        true
    }

    /// An extended big font's subshape: drawn at its place, scaled to its
    /// width and height over the font's character height; the pen stays.
    fn sub_placed(&mut self, code: u32, x: i8, y: i8, w: u8, h: u8, depth: usize) {
        if depth >= MAX_DEPTH {
            return;
        }
        let font = self.font;
        let Some(shape) = font.shape(code) else {
            return;
        };
        let mut sub = Pen {
            font,
            vertical: self.vertical,
            at: [0.0, 0.0],
            down: true,
            scale: 1.0,
            stack: Vec::new(),
            strokes: Vec::new(),
            line: Vec::new(),
        };
        sub.run(&shape.bytes, depth + 1);
        sub.lift();
        let units = self.font.height_units();
        let fx = f64::from(w) / units * self.scale;
        let fy = f64::from(h) / units * self.scale;
        let origin = [
            self.at[0] + f64::from(x) * self.scale,
            self.at[1] + f64::from(y) * self.scale,
        ];
        self.lift();
        for stroke in sub.strokes {
            self.strokes.push(
                stroke
                    .into_iter()
                    .map(|p| [origin[0] + p[0] * fx, origin[1] + p[1] * fy])
                    .collect(),
            );
        }
    }

    fn step(&mut self, dx: i8, dy: i8) {
        let to = [
            self.at[0] + f64::from(dx) * self.scale,
            self.at[1] + f64::from(dy) * self.scale,
        ];
        self.go(to);
    }

    /// The pen to a point, drawing when down.
    fn go(&mut self, to: [f64; 2]) {
        if self.down {
            if self.line.is_empty() {
                self.line.push(self.at);
            }
            self.line.push(to);
        }
        self.at = to;
    }

    /// Ends the stroke being drawn.
    fn lift(&mut self) {
        if self.line.len() >= 2 {
            self.strokes.push(std::mem::take(&mut self.line));
        } else {
            self.line.clear();
        }
    }

    /// An arc of radius `r` from the pen, which lies on it at the angle
    /// `a0`, through `sweep` (counterclockwise when positive).
    fn arc(&mut self, r: f64, a0: f64, sweep: f64) {
        if r <= 0.0 {
            return;
        }
        let center = [self.at[0] - r * a0.cos(), self.at[1] - r * a0.sin()];
        let steps = (sweep.abs() / FRAC_PI_4 * OCTANT_STEPS).ceil().max(1.0);
        let n = steps as usize;
        for k in 1..=n {
            let a = a0 + sweep * (k as f64) / steps;
            self.go([center[0] + r * a.cos(), center[1] + r * a.sin()]);
        }
    }

    /// An arc by its chord and bulge (127 a half circle, positive
    /// counterclockwise); a line when the bulge is 0.
    fn bulge(&mut self, dx: i8, dy: i8, bulge: i8) {
        let c = [f64::from(dx) * self.scale, f64::from(dy) * self.scale];
        let to = [self.at[0] + c[0], self.at[1] + c[1]];
        let b = f64::from(bulge.clamp(-127, 127)) / 127.0;
        let len = c[0].hypot(c[1]);
        if b == 0.0 || len == 0.0 {
            self.go(to);
            return;
        }
        // The arc's sweep is four times atan(b); its center lies off the
        // chord's middle, to the left for a counterclockwise arc.
        let sweep = 4.0 * b.atan();
        let mid = [self.at[0] + c[0] / 2.0, self.at[1] + c[1] / 2.0];
        let left = [-c[1] / len, c[0] / len];
        let off = len / 2.0 * (1.0 - b * b) / (2.0 * b);
        let center = [mid[0] + left[0] * off, mid[1] + left[1] * off];
        let r = (self.at[0] - center[0]).hypot(self.at[1] - center[1]);
        let a0 = (self.at[1] - center[1]).atan2(self.at[0] - center[0]);
        let steps = (sweep.abs() / FRAC_PI_4 * OCTANT_STEPS).ceil().max(1.0);
        let n = steps as usize;
        for k in 1..n {
            let a = a0 + sweep * (k as f64) / steps;
            self.go([center[0] + r * a.cos(), center[1] + r * a.sin()]);
        }
        // The chord's end exactly.
        self.go(to);
    }
}

/// An octant byte: counterclockwise (no sign), the start octant (bits 4 to
/// 6) and the count of octants (bits 0 to 2, 0 for all eight).
fn octant_byte(byte: i8) -> (bool, u8, u8) {
    let ccw = byte >= 0;
    let m = byte.unsigned_abs();
    let start = (m >> 4) & 7;
    let count = match m & 7 {
        0 => 8,
        n => n,
    };
    (ccw, start, count)
}
