// SPDX-License-Identifier: MIT
//! What a dimension measures and how its value is written (mitcad#4745).
//!
//! - **Measured** from its points: a linear dimension along its line's
//!   angle (DXF 50), an aligned one between its extension lines' origins,
//!   an angle in the sector its arc lies in, a radius or a diameter
//!   between its points on the curve and the center, an ordinate from its
//!   origin along x or y, an arc length along its arc.
//! - **Written** by its variables ([`DimVars`]): a length times DIMLFAC,
//!   rounded by DIMRND, with DIMDEC decimals, DIMZIN's zeros left out and
//!   DIMDSEP as the separator; an angle in decimal degrees (DIMADEC,
//!   DIMAZIN), in degrees, minutes and seconds (DIMAUNIT 1), in
//!   gradians (2) or radians (3); a length in scientific, engineering,
//!   architectural or fractional form by DIMLUNIT (1, 3, 4, 5) as the
//!   drawing writes its lengths in that form (feet and inches in the
//!   drawing's unit, DIMDEC the precision); DIMPOST
//!   around it (`<>` for the value, else after it); `Ø` before a
//!   diameter and `R` before a radius; a tolerance after it (DIMTOL:
//!   `±` for equal plus and minus, else stacked) or the limits instead of
//!   it (DIMLIM). The dimension's own text replaces the whole, `<>` in it
//!   standing for the value; a single space writes nothing.

use std::f64::consts::{PI, TAU};

use mitcad_geom2d::geometry::P2;

use super::style::DimVars;
use crate::entity::{DimKind, Dimension};
use crate::kinds::ArcDimension;
use crate::units::{DrawingUnits, LengthFormat};

/// A dimension's value in words: the main text, a stacked tolerance
/// (`upper` over `lower`) and the text after it, as the sheets' dimension
/// drawing writes them. A line break in its texts is `\n`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DimValue {
    pub main: String,
    pub upper: Option<String>,
    pub lower: Option<String>,
    pub after: String,
}

impl DimValue {
    /// The whole on one line.
    pub fn text(&self) -> String {
        let stack = match (&self.upper, &self.lower) {
            (Some(u), Some(l)) => format!("{u}/{l}"),
            _ => String::new(),
        };
        [self.main.as_str(), stack.as_str(), self.after.as_str()]
            .iter()
            .filter(|t| !t.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub fn is_empty(&self) -> bool {
        self.main.is_empty() && self.upper.is_none() && self.after.is_empty()
    }
}

fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn dist(a: P2, b: P2) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

fn angle_of(v: P2) -> f64 {
    v[1].atan2(v[0])
}

/// Where two lines (each by two points) cross; None when parallel.
pub fn crossing(a1: P2, b1: P2, a2: P2, b2: P2) -> Option<P2> {
    let d1 = sub(b1, a1);
    let d2 = sub(b2, a2);
    let det = d1[0] * d2[1] - d1[1] * d2[0];
    let scale = d1[0].hypot(d1[1]) * d2[0].hypot(d2[1]);
    if det.is_nan() || det.abs() <= 1e-12 * scale.max(1e-300) {
        return None;
    }
    let w = sub(a2, a1);
    let t = (w[0] * d2[1] - w[1] * d2[0]) / det;
    Some([a1[0] + d1[0] * t, a1[1] + d1[1] * t])
}

/// The angle (radians) of an angular dimension's two lines in the sector
/// its arc's point lies in: between the rays from their corner to their
/// far ends, each reversed where the point lies behind it.
pub fn two_line_angle(first: [P2; 2], second: [P2; 2], at: P2) -> Option<f64> {
    let c = crossing(first[0], first[1], second[0], second[1])?;
    let far = |a: P2, b: P2| if dist(a, c) > dist(b, c) { a } else { b };
    let unit = |v: P2| {
        let l = v[0].hypot(v[1]);
        [v[0] / l, v[1] / l]
    };
    let r1 = unit(sub(far(first[0], first[1]), c));
    let r2 = unit(sub(far(second[0], second[1]), c));
    let d = sub(at, c);
    let det = r1[0] * r2[1] - r1[1] * r2[0];
    let (s, t) = if det.abs() < 1e-12 {
        (1.0, 1.0)
    } else {
        (
            (d[0] * r2[1] - d[1] * r2[0]) / det,
            (r1[0] * d[1] - r1[1] * d[0]) / det,
        )
    };
    let r1 = if s < 0.0 { [-r1[0], -r1[1]] } else { r1 };
    let r2 = if t < 0.0 { [-r2[0], -r2[1]] } else { r2 };
    Some((r1[0] * r2[0] + r1[1] * r2[1]).clamp(-1.0, 1.0).acos())
}

/// The angle (radians) at `vertex` from the ray to `a` to the ray to `b`
/// on the side `at` lies (a reflex angle when it lies outside the smaller
/// one).
pub fn three_point_angle(vertex: P2, a: P2, b: P2, at: P2) -> f64 {
    let (ta, tb, tp) = (
        angle_of(sub(a, vertex)),
        angle_of(sub(b, vertex)),
        angle_of(sub(at, vertex)),
    );
    let sweep = (tb - ta).rem_euclid(TAU);
    let into = (tp - ta).rem_euclid(TAU);
    if into <= sweep { sweep } else { TAU - sweep }
}

/// The counter-clockwise sweep of an arc length dimension from its first
/// end (13) to its second (14) about its center (15), the way its arc
/// (DXF 40 to 41) runs.
pub fn arc_sweep(a: &ArcDimension) -> Option<f64> {
    let d = &a.dimension;
    let (c, p, q) = (d.p15?, d.p13?, d.p14?);
    let s = (angle_of(sub(q, c)) - angle_of(sub(p, c))).rem_euclid(TAU);
    let own = (a.end_angle - a.start_angle).rem_euclid(TAU);
    let own = if own == 0.0 { TAU } else { own };
    Some(if s <= own + 1e-9 { s } else { TAU - s })
}

/// What a dimension measures: a length in the drawing's unit, an angle in
/// radians; None when it lacks a point its kind needs.
pub fn measure(d: &Dimension) -> Option<f64> {
    let v = match d.kind {
        DimKind::Linear => {
            let (p, q) = (d.p13?, d.p14?);
            let (s, c) = d.rotation.sin_cos();
            ((q[0] - p[0]) * c + (q[1] - p[1]) * s).abs()
        }
        DimKind::Aligned => dist(d.p13?, d.p14?),
        DimKind::Angular => two_line_angle(
            [d.p13?, d.p14?],
            [d.p15?, d.definition],
            d.p16.unwrap_or(d.text_at),
        )?,
        DimKind::Angular3Point => three_point_angle(d.p15?, d.p13?, d.p14?, d.definition),
        DimKind::Radius | DimKind::Diameter => dist(d.p15?, d.definition),
        DimKind::Ordinate => {
            let p = d.p13?;
            if d.ordinate_x {
                p[0] - d.definition[0]
            } else {
                p[1] - d.definition[1]
            }
        }
    };
    v.is_finite().then_some(v)
}

/// What an arc length dimension measures.
pub fn measure_arc(a: &ArcDimension) -> Option<f64> {
    let d = &a.dimension;
    let r = dist(d.p15?, d.p13?);
    let v = r * arc_sweep(a)?;
    v.is_finite().then_some(v)
}

/// Whether a kind measures an angle.
pub fn is_angle(kind: DimKind) -> bool {
    matches!(kind, DimKind::Angular | DimKind::Angular3Point)
}

/// A number with `decimals` decimals, DIMZIN's zeros (`zeros`: 4 leading,
/// 8 trailing) left out and `separator` between its whole and its part.
pub fn number(v: f64, decimals: u8, zeros: u8, separator: char) -> String {
    let mut s = format!("{:.*}", usize::from(decimals.min(16)), v);
    if s.starts_with('-') && s[1..].chars().all(|c| c == '0' || c == '.') {
        s.remove(0);
    }
    if zeros & 8 != 0 && s.contains('.') {
        let trimmed = s.trim_end_matches('0').trim_end_matches('.').len();
        s.truncate(trimmed);
    }
    if zeros & 4 != 0 {
        if let Some(rest) = s.strip_prefix("0.") {
            s = format!(".{rest}");
        } else if let Some(rest) = s.strip_prefix("-0.") {
            s = format!("-.{rest}");
        }
    }
    if separator != '.' {
        s = s.replace('.', &separator.to_string());
    }
    s
}

/// An angle (radians) as written: decimal degrees, or degrees, minutes
/// and seconds.
fn angle_text(radians: f64, vars: &DimVars) -> String {
    let degrees = radians.to_degrees();
    if vars.angle_unit == 2 || vars.angle_unit == 3 {
        let (v, mark) = if vars.angle_unit == 2 {
            (radians * 200.0 / PI, "g")
        } else {
            (radians, "r")
        };
        return format!(
            "{}{mark}",
            number(
                v,
                vars.angle_decimals,
                vars.angle_zeros,
                vars.decimal_separator
            )
        );
    }
    if vars.angle_unit == 1 {
        let total = (degrees * 3600.0).round();
        let d = (total / 3600.0).trunc();
        let m = ((total - d * 3600.0) / 60.0).trunc();
        let s = total - d * 3600.0 - m * 60.0;
        let mut out = format!("{d}°");
        if m != 0.0 || s != 0.0 {
            out.push_str(&format!("{m}'"));
        }
        if s != 0.0 {
            out.push_str(&format!("{s}\""));
        }
        return out;
    }
    format!(
        "{}°",
        number(
            degrees,
            vars.angle_decimals,
            vars.angle_zeros,
            vars.decimal_separator
        )
    )
}

/// A length (already times DIMLFAC) as DIMLUNIT writes it with
/// `decimals` (DIMDEC, or DIMTDEC of a tolerance): decimal by DIMZIN's
/// zeros and DIMDSEP, else in the drawing's form of that format.
pub fn length_text(v: f64, decimals: u8, zeros: u8, vars: &DimVars) -> String {
    match LengthFormat::from_code(i64::from(vars.length_unit)) {
        Some(format) if format != LengthFormat::Decimal => {
            let units = DrawingUnits {
                length_format: format,
                length_precision: decimals,
                ..vars.units
            };
            let text = units.show_length(v);
            if format == LengthFormat::Scientific && vars.decimal_separator != '.' {
                text.replace('.', &vars.decimal_separator.to_string())
            } else {
                text
            }
        }
        _ => number(v, decimals, zeros, vars.decimal_separator),
    }
}

/// A length as written: times DIMLFAC, rounded by DIMRND.
fn length_value(v: f64, vars: &DimVars) -> f64 {
    let v = v * vars.length_factor;
    if vars.rounding > 0.0 {
        (v / vars.rounding).round() * vars.rounding
    } else {
        v
    }
}

/// A dimension's own text with DXF's codes written out: `\P` a line
/// break, `%%c` the diameter sign, `%%d` the degree sign, `%%p` plus or
/// minus.
fn own_text(text: &str) -> String {
    let mut out = text.replace("\\P", "\n");
    for (code, sign) in [("%%c", "Ø"), ("%%d", "°"), ("%%p", "±")] {
        for variant in [code.to_string(), code.to_uppercase()] {
            out = out.replace(&variant, sign);
        }
    }
    out
}

/// The value of a measurement (`measured`: a length in the drawing's
/// unit, or radians for an angle) written by the variables, with a prefix
/// (`Ø`, `R`, or none) and the dimension's own text (`own`, DXF 1).
pub fn value_text(measured: f64, angle: bool, prefix: &str, own: &str, vars: &DimVars) -> DimValue {
    if own == " " {
        return DimValue::default();
    }
    let write = |v: f64| {
        if angle {
            angle_text(v, vars)
        } else {
            length_text(length_value(v, vars), vars.decimals, vars.zeros, vars)
        }
    };
    let write_tolerance = |v: f64| {
        if angle {
            angle_text(v, vars)
        } else {
            length_text(
                v * vars.length_factor,
                vars.tolerance_decimals,
                vars.tolerance_zeros,
                vars,
            )
        }
    };
    let posted = |n: String| {
        if vars.text_format.contains("<>") {
            vars.text_format.replacen("<>", &n, 1)
        } else {
            format!("{n}{}", vars.text_format)
        }
    };
    let (mut main, upper, lower) = if vars.limits {
        (
            prefix.to_string(),
            Some(posted(write(measured + vars.plus))),
            Some(posted(write(measured - vars.minus))),
        )
    } else {
        let value = format!("{prefix}{}", posted(write(measured)));
        if vars.tolerance && (vars.plus != 0.0 || vars.minus != 0.0) {
            if (vars.plus - vars.minus).abs() <= 1e-12 * vars.plus.abs().max(1.0) {
                (
                    format!("{value} ±{}", write_tolerance(vars.plus)),
                    None,
                    None,
                )
            } else {
                let signed = |v: f64, sign: char| {
                    let t = write_tolerance(v.abs());
                    let sign = if v < 0.0 {
                        if sign == '+' { '-' } else { '+' }
                    } else {
                        sign
                    };
                    format!("{sign}{t}")
                };
                (
                    value,
                    Some(signed(vars.plus, '+')),
                    Some(signed(vars.minus, '-')),
                )
            }
        } else {
            (value, None, None)
        }
    };
    if own.is_empty() {
        return DimValue {
            main,
            upper,
            lower,
            after: String::new(),
        };
    }
    let own = own_text(own);
    match own.split_once("<>") {
        Some((before, after)) => {
            main = format!("{before}{main}");
            DimValue {
                main,
                upper,
                lower,
                after: after.trim_start().to_string(),
            }
        }
        None => DimValue {
            main: own,
            upper: None,
            lower: None,
            after: String::new(),
        },
    }
}

/// The prefix a kind's value takes.
pub fn prefix_of(kind: DimKind) -> &'static str {
    match kind {
        DimKind::Diameter => "Ø",
        DimKind::Radius => "R",
        _ => "",
    }
}
