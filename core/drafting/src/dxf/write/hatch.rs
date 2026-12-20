// SPDX-License-Identifier: MIT
//! A hatch's groups (mitcad#4746, mitcad#4748) in the order the reader
//! takes them: its pattern's name and fill, its loops (polylines or
//! edges, their source entities), its style, pattern, pixel size (with a
//! derived loop), seed points and gradient. A clockwise arc's or
//! elliptical arc's angles are written turned back (360° less each), as
//! DXF keeps them.

use super::super::read::turned;
use super::tables::{color_index, true_color};
use super::{degrees, exact, g, ga, gh, gi, gp, gp2, gr, real};
use crate::entity::{Boundary, Hatch, HatchEdge, HatchLoop};
use crate::hatch::boundary::LOOP_DERIVED;
use crate::raw::RawGroup;

/// A clockwise edge's angle as DXF writes it: 360 less the degrees that
/// read back (`to_radians`) to the angle, worked out in decimal as the
/// reader turns it back ([`turned`]), so that it reads back exactly. In
/// binary when the degrees' text is no plain decimal.
fn clockwise(radians: f64) -> String {
    let d = degrees(radians);
    turned(&real(d))
        .unwrap_or_else(|| real(exact(radians, 360.0 - d, |d| (360.0 - d).to_radians())))
}

/// An edge's angle as DXF writes it.
fn edge_angle(code: i32, radians: f64, ccw: bool) -> RawGroup {
    if ccw {
        ga(code, radians)
    } else {
        g(code, clockwise(radians))
    }
}

/// The pixel size written (DXF 47).
const PIXEL_SIZE: f64 = 1.0;

pub(super) fn hatch_groups(h: &Hatch) -> Vec<RawGroup> {
    let mut out = vec![g(100, "AcDbHatch")];
    gp(&mut out, 10, [0.0, 0.0]);
    out.extend([gr(210, 0.0), gr(220, 0.0), gr(230, 1.0)]);
    out.push(g(2, h.pattern.clone()));
    out.push(gi(70, i64::from(h.solid)));
    out.push(gi(71, i64::from(h.associative)));
    out.push(gi(91, h.loops.len() as i64));
    for l in &h.loops {
        hatch_loop(&mut out, l);
    }
    out.push(gi(75, i64::from(h.style)));
    out.push(gi(76, i64::from(h.pattern_type)));
    if !h.solid || h.angle != 0.0 || h.scale != 1.0 || h.double {
        out.push(ga(52, h.angle));
        out.push(gr(41, h.scale));
        out.push(gi(77, i64::from(h.double)));
    }
    if !h.solid && !h.pattern_lines.is_empty() {
        out.push(gi(78, h.pattern_lines.len() as i64));
        for p in &h.pattern_lines {
            out.push(ga(53, p.angle));
            out.push(gr(43, p.base[0]));
            out.push(gr(44, p.base[1]));
            out.push(gr(45, p.offset[0]));
            out.push(gr(46, p.offset[1]));
            out.push(gi(79, p.dashes.len() as i64));
            out.extend(p.dashes.iter().map(|d| gr(49, *d)));
        }
    }
    // The pixel size (47) before the seed points of a hatch with a derived
    // loop (DXF 92 bit 4, as the hatch command makes them): a strict reader
    // wants it there ("expected group code 47") and refuses it in any
    // other hatch ("expected group code 98", mitcad#5033). A program works
    // it out again when it fills the hatch, so one drawing unit.
    if h.loops.iter().any(|l| l.flags & LOOP_DERIVED != 0) {
        out.push(gr(47, PIXEL_SIZE));
    }
    out.push(gi(98, h.seeds.len() as i64));
    for s in &h.seeds {
        gp2(&mut out, 10, *s);
    }
    if let Some(gradient) = &h.gradient {
        // In the order a strict reader takes them: 450, 451, the angle
        // and shift, 452, the tint, then the colours; any other order and
        // it discards the drawing ("expected group code 460").
        out.push(gi(450, 1));
        out.push(gi(451, 0));
        out.push(gr(460, gradient.angle));
        out.push(gr(461, gradient.shift));
        out.push(gi(452, i64::from(gradient.one_color)));
        out.push(gr(462, gradient.tint));
        out.push(gi(453, gradient.colors.len() as i64));
        let n = gradient.colors.len();
        for (i, c) in gradient.colors.iter().enumerate() {
            let at = if n > 1 {
                i as f64 / (n - 1) as f64
            } else {
                0.0
            };
            out.push(gr(463, at));
            match true_color(*c) {
                Some(rgb) => {
                    out.push(gi(63, 7));
                    out.push(gi(421, rgb));
                }
                None => out.push(gi(63, color_index(*c))),
            }
        }
        out.push(g(470, gradient.name.clone()));
    }
    out
}

fn hatch_loop(out: &mut Vec<RawGroup>, l: &HatchLoop) {
    match &l.boundary {
        Boundary::Polyline { vertices, closed } => {
            out.push(gi(92, i64::from(l.flags | 2)));
            let bulges = vertices.iter().any(|v| v.bulge != 0.0);
            out.push(gi(72, i64::from(bulges)));
            out.push(gi(73, i64::from(*closed)));
            out.push(gi(93, vertices.len() as i64));
            for v in vertices {
                gp2(out, 10, v.at);
                if bulges {
                    out.push(gr(42, v.bulge));
                }
            }
        }
        Boundary::Edges { edges } => {
            out.push(gi(92, i64::from(l.flags & !2)));
            out.push(gi(93, edges.len() as i64));
            for e in edges {
                edge(out, e);
            }
        }
    }
    out.push(gi(97, l.sources.len() as i64));
    for s in &l.sources {
        out.push(gh(330, *s));
    }
}

fn edge(out: &mut Vec<RawGroup>, e: &HatchEdge) {
    match e {
        HatchEdge::Line { start, end } => {
            out.push(gi(72, 1));
            gp2(out, 10, *start);
            gp2(out, 11, *end);
        }
        HatchEdge::Arc {
            center,
            radius,
            start_angle,
            end_angle,
            ccw,
        } => {
            out.push(gi(72, 2));
            gp2(out, 10, *center);
            out.push(gr(40, *radius));
            out.push(edge_angle(50, *start_angle, *ccw));
            out.push(edge_angle(51, *end_angle, *ccw));
            out.push(gi(73, i64::from(*ccw)));
        }
        HatchEdge::Ellipse {
            center,
            major_axis,
            ratio,
            start,
            end,
            ccw,
        } => {
            out.push(gi(72, 3));
            gp2(out, 10, *center);
            gp2(out, 11, *major_axis);
            out.push(gr(40, *ratio));
            out.push(edge_angle(50, *start, *ccw));
            out.push(edge_angle(51, *end, *ccw));
            out.push(gi(73, i64::from(*ccw)));
        }
        HatchEdge::Spline {
            degree,
            knots,
            control,
            weights,
        } => {
            let rational = !weights.is_empty() && weights.len() == control.len();
            out.push(gi(72, 4));
            out.push(gi(94, i64::from(*degree)));
            out.push(gi(73, i64::from(rational)));
            out.push(gi(74, 0));
            out.push(gi(95, knots.len() as i64));
            out.push(gi(96, control.len() as i64));
            out.extend(knots.iter().map(|k| gr(40, *k)));
            for (i, p) in control.iter().enumerate() {
                gp2(out, 10, *p);
                if rational {
                    out.push(gr(42, weights[i]));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{clockwise, turned};

    #[test]
    fn a_clockwise_angle_reads_back_exactly() {
        let stored =
            [0.0f64, 12.5, 90.0, 123.456_789, 270.0, 359.9].map(|deg| (360.0 - deg).to_radians());
        // And angles that 360 less binary degrees do not reach.
        let others = [0.3, 1.1, 2.9, 4.25, -0.7, 7.0];
        for radians in stored.into_iter().chain(others) {
            let written = clockwise(radians);
            // As the reader turns it back.
            let back: f64 = turned(&written).unwrap().parse().unwrap();
            assert_eq!(back.to_radians(), radians, "{radians}: {written}");
        }
        assert_eq!(turned("342.5").as_deref(), Some("17.5"));
        assert_eq!(turned("17").as_deref(), Some("343.0"));
        assert_eq!(turned("-0.25").as_deref(), Some("360.25"));
        assert_eq!(turned("400.125").as_deref(), Some("-40.125"));
        assert_eq!(turned("1e3"), None);
    }
}
