// SPDX-License-Identifier: MIT
//! The DXF reader's hatches (mitcad#4746): `HATCH` with its boundary loops
//! (polylines with bulges, or edges: lines, arcs, elliptical arcs,
//! splines), each loop's source entities, the pattern's lines, the seed
//! points and a gradient fill (groups 450 to 470), from the DXF reference.
//!
//! A loop's groups come in order, so they are read in turn after the loop
//! count (91). A clockwise arc's or elliptical arc's angles are kept as
//! DXF writes them turned (360° less each), so that the edge keeps its own
//! angles ([`crate::entity::HatchEdge`]). A predefined pattern whose lines
//! the file leaves out takes them from the library.

use mitcad_dxf::{Pair, Record};
use mitcad_geom2d::geometry::P2;

use super::{Ocs, Skip, color_index, ocs};
use crate::entity::{Boundary, Color, Gradient, Hatch, HatchEdge, HatchLoop, PatternLine, Vertex};
use crate::handle::Handle;
use crate::hatch::library;

/// A hatch's groups, read in turn.
struct Cursor<'a> {
    pairs: &'a [Pair],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn peek(&self) -> Option<i32> {
        self.pairs.get(self.at).map(|p| p.code)
    }

    fn peek_at(&self, k: usize) -> Option<i32> {
        self.pairs.get(self.at + k).map(|p| p.code)
    }

    /// The next group, which must be `code`.
    fn want(&mut self, code: i32) -> Result<&'a Pair, Skip> {
        match self.pairs.get(self.at) {
            Some(p) if p.code == code => {
                self.at += 1;
                Ok(p)
            }
            Some(p) => Err(Skip::Defect(format!(
                "group {} where the hatch's group {code} belongs",
                p.code
            ))),
            None => Err(Skip::Defect(format!(
                "the hatch ends where its group {code} belongs"
            ))),
        }
    }

    fn real(&mut self, code: i32) -> Result<f64, Skip> {
        Ok(self.want(code)?.f64()?)
    }

    fn int(&mut self, code: i32) -> Result<i64, Skip> {
        Ok(self.want(code)?.int()?)
    }

    fn point(&mut self, code: i32) -> Result<P2, Skip> {
        Ok([self.real(code)?, self.real(code + 10)?])
    }

    /// A count, no more than the groups left.
    fn count(&mut self, code: i32) -> Result<usize, Skip> {
        let n = self.int(code)?;
        usize::try_from(n)
            .ok()
            .filter(|n| *n <= self.pairs.len())
            .ok_or_else(|| Skip::Defect(format!("a count of {n} in group {code}")))
    }

    /// The next group's value if it is `code`.
    fn take_real(&mut self, code: i32) -> Result<Option<f64>, Skip> {
        if self.peek() == Some(code) {
            Ok(Some(self.real(code)?))
        } else {
            Ok(None)
        }
    }
}

/// Reads a `HATCH`.
pub(super) fn hatch(record: &Record<'_>) -> Result<Hatch, Skip> {
    if ocs(record, "HATCH")? == Ocs::Mirrored {
        return Err(Skip::NotRead("HATCH seen from below".to_string()));
    }
    let pairs = record.pairs;
    // Its own groups start at its subclass marker (anywhere in a file
    // without markers).
    let start = pairs
        .iter()
        .position(|p| p.code == 100 && p.value.trim() == "AcDbHatch")
        .map_or(0, |i| i + 1);
    let own = &pairs[start..];
    let loops_at = own.iter().position(|p| p.code == 91).unwrap_or(own.len());
    let head = &own[..loops_at];
    let first = |code: i32| head.iter().find(|p| p.code == code);
    let pattern = first(2)
        .map(|p| p.value.trim().to_string())
        .unwrap_or_default();
    let solid = match first(70) {
        Some(p) => p.int()? & 1 != 0,
        None => false,
    };
    let associative = match first(71) {
        Some(p) => p.int()? & 1 != 0,
        None => false,
    };
    let mut c = Cursor {
        pairs: own,
        at: loops_at,
    };
    let mut loops = Vec::new();
    if c.peek() == Some(91) {
        let n = c.count(91)?;
        for _ in 0..n {
            loops.push(hatch_loop(&mut c)?);
        }
    }
    let mut style = 0u8;
    let mut pattern_type = 1u8;
    let mut angle = 0.0;
    let mut scale = 1.0;
    let mut double = false;
    let mut pattern_lines = Vec::new();
    let mut seeds = Vec::new();
    let mut gradient_on = false;
    let mut gradient = Gradient {
        name: String::new(),
        angle: 0.0,
        shift: 0.0,
        one_color: false,
        tint: 0.0,
        colors: Vec::new(),
    };
    while let Some(code) = c.peek() {
        match code {
            1001 => break,
            75 => {
                style = u8::try_from(c.int(75)?)
                    .ok()
                    .filter(|s| *s <= 2)
                    .unwrap_or(0)
            }
            76 => {
                pattern_type = u8::try_from(c.int(76)?)
                    .ok()
                    .filter(|t| *t <= 2)
                    .unwrap_or(1)
            }
            52 => angle = c.real(52)?.to_radians(),
            41 => {
                let s = c.real(41)?;
                if s > 0.0 {
                    scale = s;
                }
            }
            77 => double = c.int(77)? != 0,
            78 => {
                let n = c.count(78)?;
                for _ in 0..n {
                    pattern_lines.push(pattern_line(&mut c)?);
                }
            }
            98 => {
                let n = c.count(98)?;
                for _ in 0..n {
                    seeds.push(c.point(10)?);
                }
            }
            450 => gradient_on = c.int(450)? != 0,
            452 => gradient.one_color = c.int(452)? != 0,
            453 => {
                let n = c.count(453)?;
                for _ in 0..n {
                    c.real(463)?;
                    let mut color = Color::ByLayer;
                    while let Some(code @ (63 | 421)) = c.peek() {
                        let v = c.int(code)?;
                        color = if code == 421 {
                            let v = u32::try_from(v).unwrap_or(0);
                            Color::Rgb([
                                ((v >> 16) & 0xFF) as u8,
                                ((v >> 8) & 0xFF) as u8,
                                (v & 0xFF) as u8,
                            ])
                        } else if color == Color::ByLayer {
                            color_index(v)
                        } else {
                            color
                        };
                    }
                    gradient.colors.push(color);
                }
            }
            460 => gradient.angle = c.real(460)?,
            461 => gradient.shift = c.real(461)?,
            462 => gradient.tint = c.real(462)?,
            470 => gradient.name = c.want(470)?.value.trim().to_ascii_uppercase(),
            _ => c.at += 1,
        }
    }
    if !solid && pattern_lines.is_empty() && pattern_type != 0 {
        // A predefined pattern without its lines: the library's.
        pattern_lines = library::pattern_lines(&pattern, angle, scale, 1.0).unwrap_or_default();
    }
    let gradient = (gradient_on && !gradient.name.is_empty()).then_some(gradient);
    Ok(Hatch {
        pattern,
        solid,
        associative,
        style,
        pattern_type,
        angle,
        scale,
        double,
        loops,
        pattern_lines,
        seeds,
        gradient,
    })
}

/// A boundary loop: its flags (92), a polyline or edges, its sources.
fn hatch_loop(c: &mut Cursor<'_>) -> Result<HatchLoop, Skip> {
    let flags = u32::try_from(c.int(92)?)
        .map_err(|_| Skip::Defect("negative boundary loop flags".to_string()))?;
    let boundary = if flags & 2 != 0 {
        let has_bulge = c.int(72)? != 0;
        let closed = c.int(73)? != 0;
        let n = c.count(93)?;
        let mut vertices = Vec::with_capacity(n);
        for _ in 0..n {
            let at = c.point(10)?;
            let bulge = if has_bulge || c.peek() == Some(42) {
                c.take_real(42)?.unwrap_or(0.0)
            } else {
                0.0
            };
            vertices.push(Vertex {
                bulge,
                ..Vertex::at(at)
            });
        }
        Boundary::Polyline { vertices, closed }
    } else {
        let n = c.count(93)?;
        let mut edges = Vec::with_capacity(n);
        for _ in 0..n {
            edges.push(edge(c)?);
        }
        Boundary::Edges { edges }
    };
    let mut sources = Vec::new();
    if c.peek() == Some(97) {
        let n = c.count(97)?;
        for _ in 0..n {
            if let Some(h) = Handle::parse_hex(&c.want(330)?.value) {
                sources.push(h);
            }
        }
    }
    Ok(HatchLoop {
        flags,
        boundary,
        sources,
    })
}

/// A clockwise arc's angle as DXF writes it, turned back (degrees in,
/// radians out). The turn is worked out on the group's decimal text, so
/// that the degrees are rounded once only: a written angle reads back
/// exactly ([`turned`]).
fn arc_angle(group: &Pair, ccw: bool) -> Result<f64, Skip> {
    let degrees = group.f64()?;
    if ccw {
        return Ok(degrees.to_radians());
    }
    let back = turned(group.value.trim())
        .and_then(|t| t.parse::<f64>().ok())
        .filter(|d| d.is_finite())
        .unwrap_or(360.0 - degrees);
    Ok(back.to_radians())
}

/// `360 - text` worked out exactly in decimal, as decimal text with a
/// point: how a clockwise hatch edge's angle is turned, both ways. None
/// for text that is not a plain decimal number (an exponent, too many
/// digits).
pub(in crate::dxf) fn turned(text: &str) -> Option<String> {
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    let plain = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if (whole.is_empty() && fraction.is_empty()) || !plain(whole) || !plain(fraction) {
        return None;
    }
    let width = fraction.len();
    let places = u32::try_from(width).ok()?;
    let unit = 10i128.checked_pow(places)?;
    let mut value: i128 = 0;
    for b in whole.bytes().chain(fraction.bytes()) {
        value = value.checked_mul(10)?.checked_add(i128::from(b - b'0'))?;
    }
    if negative {
        value = -value;
    }
    let rest = 360i128.checked_mul(unit)?.checked_sub(value)?;
    let sign = if rest < 0 { "-" } else { "" };
    let (rest, unit) = (rest.unsigned_abs(), unit.unsigned_abs());
    let (whole, fraction) = (rest / unit, rest % unit);
    Some(if width == 0 {
        format!("{sign}{whole}.0")
    } else {
        format!("{sign}{whole}.{fraction:0width$}")
    })
}

/// An edge of a loop (72: 1 line, 2 arc, 3 elliptical arc, 4 spline).
fn edge(c: &mut Cursor<'_>) -> Result<HatchEdge, Skip> {
    Ok(match c.int(72)? {
        1 => HatchEdge::Line {
            start: c.point(10)?,
            end: c.point(11)?,
        },
        2 => {
            let center = c.point(10)?;
            let radius = c.real(40)?;
            let start = c.want(50)?;
            let end = c.want(51)?;
            let ccw = c.int(73)? != 0;
            HatchEdge::Arc {
                center,
                radius,
                start_angle: arc_angle(start, ccw)?,
                end_angle: arc_angle(end, ccw)?,
                ccw,
            }
        }
        3 => {
            let center = c.point(10)?;
            let major_axis = c.point(11)?;
            let ratio = c.real(40)?;
            let start = c.want(50)?;
            let end = c.want(51)?;
            let ccw = c.int(73)? != 0;
            if major_axis == [0.0, 0.0] || ratio <= 0.0 || ratio > 1.0 {
                return Err(Skip::Defect(
                    "an elliptical edge without its axes".to_string(),
                ));
            }
            HatchEdge::Ellipse {
                center,
                major_axis,
                ratio,
                start: arc_angle(start, ccw)?,
                end: arc_angle(end, ccw)?,
                ccw,
            }
        }
        4 => {
            let degree = u32::try_from(c.int(94)?)
                .ok()
                .filter(|d| (1..=25).contains(d))
                .ok_or_else(|| {
                    Skip::Defect("a spline edge's degree outside 1 to 25".to_string())
                })?;
            let rational = c.int(73)? != 0;
            c.int(74)?;
            let knot_count = c.count(95)?;
            let control_count = c.count(96)?;
            let mut knots = Vec::with_capacity(knot_count);
            for _ in 0..knot_count {
                knots.push(c.real(40)?);
            }
            let mut control = Vec::with_capacity(control_count);
            let mut weights = Vec::new();
            for _ in 0..control_count {
                control.push(c.point(10)?);
                if let Some(w) = c.take_real(42)? {
                    weights.push(w);
                }
            }
            if !rational || weights.len() != control.len() {
                weights.clear();
            }
            // Fit points and end tangents (97, 11, 12, 13), when the file
            // has them: the next 97 is the loop's source count unless fit
            // points follow it or, for no fit points, what never follows
            // the loop's: a tangent (12), another edge (72, mitcad#6546)
            // or the loop's own 97.
            if c.peek() == Some(97) {
                let n = c.pairs[c.at].int()?;
                let next = c.peek_at(1);
                let fit =
                    (n > 0 && next == Some(11)) || (n == 0 && matches!(next, Some(12 | 72 | 97)));
                if fit {
                    let n = c.count(97)?;
                    for _ in 0..n {
                        c.point(11)?;
                    }
                }
            }
            if c.peek() == Some(12) {
                c.point(12)?;
                c.point(13)?;
            }
            HatchEdge::Spline {
                degree,
                knots,
                control,
                weights,
            }
        }
        other => {
            return Err(Skip::Defect(format!("a boundary edge of type {other}")));
        }
    })
}

/// A pattern line: 53 angle, 43 and 44 base, 45 and 46 offset, 79 dash
/// count and the dashes (49).
fn pattern_line(c: &mut Cursor<'_>) -> Result<PatternLine, Skip> {
    let angle = c.real(53)?.to_radians();
    let base = [c.real(43)?, c.real(44)?];
    let offset = [c.real(45)?, c.real(46)?];
    let n = c.count(79)?;
    let mut dashes = Vec::with_capacity(n);
    for _ in 0..n {
        dashes.push(c.real(49)?);
    }
    Ok(PatternLine {
        angle,
        base,
        offset,
        dashes,
    })
}
