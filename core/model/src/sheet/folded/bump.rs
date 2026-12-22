// SPDX-License-Identifier: MIT
//! Bump Bending (mitcad#5823, GitHub mitcad/Mitcad#1830): a smooth turn made
//! on a press brake as a series of small bends, every bend line straight and
//! parallel across the whole width of one continuous sheet.
//!
//! The geometry, in the plane across the bend lines: the flats are tangent
//! to the target's inside (the inside surface of the bend or of the drawn
//! turn), the two end walls on their own lines, and each corner where two
//! flats meet is rounded at the Tooling Radius `r`. A turn of `n` hits turns
//! `a = A / n` at each (`A` the whole turn, its sign kept); a circular
//! target of inside radius `R` puts its flats tangent at equal steps, so the
//! formed inside profile is farthest from the target at the middle of each
//! rounded corner: `(R - r) (sec(a / 2) - 1)`, each flat between two hits
//! `2 (R - r) tan(a / 2)` long on the inside, and the walls run on
//! `(R - r) tan(a / 2)` past where the target's turn began. Another curve
//! (an ellipse's arc, a spline) turning one way has its flats tangent where
//! its tangent turns by those equal steps; its deviation is measured
//! between the formed inside profile and the curve's inside, both ways.
//!
//! Automatic (no count) takes the fewest hits that the Maximum Angle per
//! Bend allows whose deviation stays within the Maximum Deviation; Manual
//! takes the count and warns when it leaves more. Each hit is a bend of the
//! sheet (its allowance by the rules' method from its angle, radius and the
//! thickness), so Flat Pattern, Bend Order, the bend table and the DXF list
//! every hit; the target's own bend is gone from the sheet.
//!
//! An existing bend is replaced in its sheet: its strip and seams go, the
//! two walls beside it run on to the first and the last hit (a strip of
//! each united with its panel, the generated curves `0` to `3` on the fixed
//! wall's side and `4` to `7` on the other, `/2` and `/6` their new edges,
//! as Extend's), and the hits and the flats between them are the feature's
//! bends `0..n` and panels `1..n` (a Contour Flange's curve numbering). A
//! sketched profile is a standalone Contour Flange's chain
//! (`contour::chain_sheet`) whose every curve between two lines is replaced
//! by the hits' virtual sharps, each of the Tooling Radius.

use mitcad_vec3::{add, distance, dot, scale, sub};

use super::bends::{BendMetrics, add_bend_strip, construction, port_frame_between, side};
use super::contour::{Chain, chain_sheet};
use super::*;
use crate::features::FeatureInputs;
use crate::features::sheet_bump::{DEFAULT_DEVIATION, MAX_HITS, SheetBumpBendDef, values_refusal};
use crate::features::sheet_contour::{ContourSide, SheetContourDef, rules_of};
use crate::sketch::geometry as g2;

type P2 = [f64; 2];

/// A formed profile ([`formed`]): the virtual sharps on the chain, the
/// inside polyline, the shortest and longest flat between two hits.
type Formed = (Vec<P2>, Vec<P2>, Option<(f64, f64)>);

/// A profile's chain made of hits ([`faceted_chain`]): its points, each
/// corner's inside radius where given, the turns made.
pub(super) type FacetedChain = (Vec<P2>, Vec<Option<f64>>, Vec<Faceted>);

/// The most hits a turn along a curve other than an arc takes: its
/// deviation is measured, not computed.
const MAX_CURVE_HITS: usize = 200;

/// A turn's ends must be tangent to the lines beside it this closely (the
/// sine of the angle between them), as a Contour Flange's arcs.
const TANGENT: f64 = 1e-6;

/// What limits the hits of every turn: the feature's values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Limits {
    /// Tooling Radius: every hit's inside radius.
    pub(super) tooling: f64,
    /// Minimum Inside Radius.
    pub(super) min_radius: Option<f64>,
    /// Manual's Number of Bends; none: Automatic.
    pub(super) count: Option<usize>,
    /// Automatic's Maximum Angle per Bend.
    pub(super) max_angle: Option<f64>,
    /// Maximum Deviation.
    pub(super) deviation: f64,
}

impl Limits {
    fn check(&self) -> Result<(), String> {
        if !(self.tooling.is_finite() && self.tooling > TOLERANCE) {
            return Err("the Tooling Radius must be above zero".into());
        }
        if let Some(min) = self.min_radius
            && self.tooling < min - TOLERANCE
        {
            return Err(format!(
                "the Tooling Radius ({} mm) is below the Minimum Inside Radius ({} mm) the \
                 tooling makes: use a larger Tooling Radius",
                number(self.tooling, 3),
                number(min, 3)
            ));
        }
        Ok(())
    }

    /// The fewest hits the Maximum Angle per Bend allows for a turn of
    /// `total`.
    fn least(&self, total: f64) -> usize {
        match self.max_angle {
            Some(cap) if cap > 0.0 => ((total.abs() / cap) - 1e-9).ceil().max(1.0) as usize,
            _ => 1,
        }
    }
}

/// `value` with at most `places` decimals, no trailing zeros.
fn number(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// What one turn is made of.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Plan {
    pub(super) count: usize,
    /// Each hit's angle, signed as the turn.
    pub(super) angle: f64,
    /// The largest distance between the formed inside profile and the
    /// target's.
    pub(super) deviation: f64,
}

/// The deviation of `count` hits of the Tooling Radius `tooling` from a
/// circular turn of inside radius `inside` turning `total`: `(R - r)
/// (sec(a / 2) - 1)`.
pub(super) fn circular_deviation(inside: f64, tooling: f64, total: f64, count: usize) -> f64 {
    let half = total.abs() / count as f64 / 2.0;
    (inside - tooling) * (1.0 / half.cos() - 1.0)
}

/// A turn of `total` (radians, signed) that hits can make.
fn turn_check(total: f64) -> Result<(), String> {
    if !total.is_finite() || total.abs() <= 1e-9 {
        return Err("the lines beside the turn run on in one line: there is no turn".into());
    }
    if total.abs() >= std::f64::consts::PI - 1e-9 {
        return Err(
            "the turn is 180 degrees or more: its walls have no corner the flats can be fitted \
             to"
            .into(),
        );
    }
    Ok(())
}

/// The refusal when no count of hits up to `most` keeps within the
/// Maximum Deviation.
fn too_many(limits: &Limits, most: usize) -> String {
    format!(
        "no number of bends up to {most} keeps the formed inside profile within the Maximum \
         Deviation of {} mm: allow a larger deviation, or a larger Maximum Angle per Bend",
        number(limits.deviation, 3)
    )
}

/// The hits of a circular turn of inside radius `inside` turning `total`.
pub(super) fn plan_circular(inside: f64, total: f64, limits: &Limits) -> Result<Plan, String> {
    limits.check()?;
    turn_check(total)?;
    if limits.tooling >= inside - TOLERANCE {
        return Err(format!(
            "the Tooling Radius ({} mm) is not smaller than the turn's Inside Radius ({} mm): \
             the flats between the bends would be shorter than their setbacks; use a smaller \
             Tooling Radius",
            number(limits.tooling, 3),
            number(inside, 3)
        ));
    }
    let plan = |count: usize| Plan {
        count,
        angle: total / count as f64,
        deviation: circular_deviation(inside, limits.tooling, total, count),
    };
    if let Some(count) = limits.count {
        return Ok(plan(count.max(1)));
    }
    let least = limits.least(total);
    if least > MAX_HITS {
        return Err(too_many(limits, MAX_HITS));
    }
    (least..=MAX_HITS)
        .map(plan)
        .find(|p| p.deviation <= limits.deviation + 1e-12)
        .ok_or_else(|| too_many(limits, MAX_HITS))
}

/// A line through `point` along the unit `dir`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Line {
    point: P2,
    dir: P2,
}

impl Line {
    fn moved(self, by: P2) -> Self {
        Self {
            point: g2::add(self.point, by),
            dir: self.dir,
        }
    }
}

/// Where two lines cross.
fn meet(a: Line, b: Line) -> Result<P2, String> {
    let denom = g2::cross(a.dir, b.dir);
    if denom.abs() <= 1e-12 {
        return Err("two flats of the turn run parallel: they have no corner".into());
    }
    let t = g2::cross(g2::sub(b.point, a.point), b.dir) / denom;
    Ok(g2::add(a.point, g2::scale(a.dir, t)))
}

/// The signed angle from `a` to `b` (unit vectors).
fn turned(a: P2, b: P2) -> f64 {
    g2::cross(a, b).atan2(g2::dot(a, b))
}

fn direction(angle: f64) -> P2 {
    [angle.cos(), angle.sin()]
}

/// The target a turn's flats are fitted to, on the chain (the drawn
/// surface).
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Target {
    /// An arc: its centre and radius.
    Arc { center: P2, radius: f64 },
    /// Another curve, run from the parameter `from` to `to`.
    Curve {
        curve: g2::Curve2,
        from: f64,
        to: f64,
    },
}

/// One turn of a profile as the chain runs: the line before it (its start,
/// then where the turn begins), the line after it (where the turn ends,
/// then its end) and the curve between.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Turn {
    pub(super) before: [P2; 2],
    pub(super) after: [P2; 2],
    pub(super) target: Target,
}

/// A turn made of hits: its plan, the hits' virtual sharps on the chain,
/// the target's and the formed inside sections (polylines in the chain's
/// plane) and the shortest and longest flat between two hits on the
/// inside (none with one hit).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Faceted {
    pub(super) plan: Plan,
    pub(super) corners: Vec<P2>,
    pub(super) ideal: Vec<P2>,
    pub(super) formed: Vec<P2>,
    pub(super) flats: Option<(f64, f64)>,
}

/// A curve's samples as the turn runs along it: parameter, point and unit
/// tangent, and the tangent's turn from the line before it.
struct Samples {
    params: Vec<f64>,
    points: Vec<P2>,
    turns: Vec<f64>,
}

fn tangent_at(curve: &g2::Curve2, t: f64, sign: f64) -> Option<P2> {
    let d = g2::scale(curve.eval(t)[1], sign);
    (g2::norm(d) > 1e-12).then(|| g2::unit(d))
}

/// Samples of a curve turn, refused where its ends are not tangent to the
/// lines beside it, where it turns one way and then back, or where it
/// turns otherwise than they do.
fn sampled(
    curve: &g2::Curve2,
    from: f64,
    to: f64,
    u0: P2,
    u1: P2,
    total: f64,
) -> Result<Samples, String> {
    const COUNT: usize = 720;
    let sign = (to - from).signum();
    let mut params = Vec::with_capacity(COUNT + 1);
    let mut points = Vec::with_capacity(COUNT + 1);
    let mut turns = Vec::with_capacity(COUNT + 1);
    let mut last: Option<P2> = None;
    for i in 0..=COUNT {
        let t = from + (to - from) * i as f64 / COUNT as f64;
        let tangent = tangent_at(curve, t, sign)
            .ok_or("the curve of the turn has a point without a direction")?;
        let turn = match last {
            None => turned(u0, tangent),
            Some(before) => turns.last().copied().unwrap_or(0.0) + turned(before, tangent),
        };
        params.push(t);
        points.push(curve.point(t));
        turns.push(turn);
        last = Some(tangent);
    }
    let first = tangent_at(curve, from, sign).expect("sampled");
    let end = last.expect("sampled");
    if g2::cross(u0, first).abs() > TANGENT
        || g2::dot(u0, first) <= 0.0
        || g2::cross(end, u1).abs() > TANGENT
        || g2::dot(end, u1) <= 0.0
    {
        return Err(
            "the curve between the lines does not run on tangent to the lines beside it".into(),
        );
    }
    if turns
        .windows(2)
        .any(|w| (w[1] - w[0]) * total.signum() < -1e-9)
    {
        return Err(
            "the curve between the lines turns one way and then back: Bump Bending follows a \
             curve that turns one way"
                .into(),
        );
    }
    if (turns[COUNT] - total).abs() > 1e-6 {
        return Err("the curve between the lines does not turn as the lines beside it do".into());
    }
    Ok(Samples {
        params,
        points,
        turns,
    })
}

/// Where the curve's tangent has turned `want` from the line before it,
/// and its point there.
fn station(curve: &g2::Curve2, samples: &Samples, sign: f64, want: f64, u0: P2) -> P2 {
    let s = want.signum();
    let i = samples
        .turns
        .windows(2)
        .position(|w| (w[0] - want) * s <= 0.0 && (w[1] - want) * s >= 0.0)
        .unwrap_or(samples.turns.len() - 2);
    let (mut lo, mut hi) = (samples.params[i], samples.params[i + 1]);
    let base = samples.turns[i];
    let start = tangent_at(curve, lo, sign).unwrap_or(u0);
    for _ in 0..60 {
        let mid = (lo + hi) / 2.0;
        let turn = base + tangent_at(curve, mid, sign).map_or(0.0, |t| turned(start, t));
        if (turn - want) * s < 0.0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    curve.point((lo + hi) / 2.0)
}

/// The distance from `p` to a polyline.
fn to_polyline(p: P2, line: &[P2]) -> f64 {
    line.windows(2)
        .map(|w| {
            let d = g2::sub(w[1], w[0]);
            let length = g2::dot(d, d);
            let t = if length <= 0.0 {
                0.0
            } else {
                (g2::dot(g2::sub(p, w[0]), d) / length).clamp(0.0, 1.0)
            };
            g2::dist(p, g2::add(w[0], g2::scale(d, t)))
        })
        .fold(f64::INFINITY, f64::min)
}

/// The largest distance of either polyline from the other.
fn hausdorff(a: &[P2], b: &[P2]) -> f64 {
    let one = a.iter().map(|p| to_polyline(*p, b)).fold(0.0, f64::max);
    let two = b.iter().map(|p| to_polyline(*p, a)).fold(0.0, f64::max);
    one.max(two)
}

/// The formed profile of the flats `lines` (on the chain, in order: the
/// wall before, the flats, the wall after), the inside `offset` towards the
/// turn's inside from the chain, each corner rounded at `tooling` on the
/// inside: the virtual sharps on the chain, the inside polyline from
/// `start` (where the target's turn begins on the inside) to `end`, and the
/// shortest and longest flat between two hits. Refused where a flat or a
/// wall is not longer than the setbacks of its bends.
fn formed(
    lines: &[Line],
    walls: (P2, P2),
    offset: f64,
    tooling: f64,
    sign: f64,
    ends: (P2, P2),
) -> Result<Formed, String> {
    let inward = |dir: P2| g2::scale(g2::perp(dir), sign);
    let mut corners = Vec::with_capacity(lines.len() - 1);
    let mut centers = Vec::with_capacity(lines.len() - 1);
    for w in lines.windows(2) {
        corners.push(meet(w[0], w[1])?);
        let (a, b) = (
            w[0].moved(g2::scale(inward(w[0].dir), offset + tooling)),
            w[1].moved(g2::scale(inward(w[1].dir), offset + tooling)),
        );
        centers.push(meet(a, b)?);
    }
    // Where each rounded corner begins and ends on the inside.
    let touch: Vec<(P2, P2)> = centers
        .iter()
        .enumerate()
        .map(|(k, c)| {
            (
                g2::sub(*c, g2::scale(inward(lines[k].dir), tooling)),
                g2::sub(*c, g2::scale(inward(lines[k + 1].dir), tooling)),
            )
        })
        .collect();
    let first = lines[0].dir;
    let wall = g2::add(walls.0, g2::scale(inward(first), offset));
    if g2::dot(g2::sub(touch[0].0, wall), first) <= TOLERANCE {
        return Err(
            "the line before the turn is not longer than the first bend's setback: lengthen it, \
             or use a smaller Tooling Radius"
                .into(),
        );
    }
    let last = lines[lines.len() - 1].dir;
    let wall = g2::add(walls.1, g2::scale(inward(last), offset));
    if g2::dot(g2::sub(wall, touch[touch.len() - 1].1), last) <= TOLERANCE {
        return Err(
            "the line after the turn is not longer than the last bend's setback: lengthen it, or \
             use a smaller Tooling Radius"
                .into(),
        );
    }
    let mut flats: Option<(f64, f64)> = None;
    for k in 1..touch.len() {
        let flat = g2::dot(g2::sub(touch[k].0, touch[k - 1].1), lines[k].dir);
        if flat <= TOLERANCE {
            return Err(
                "the flats between the bends are not longer than the bends' setbacks (the curve \
                 is tighter there than the Tooling Radius): use fewer bends, or a smaller \
                 Tooling Radius"
                    .into(),
            );
        }
        flats = Some(flats.map_or((flat, flat), |(lo, hi)| (lo.min(flat), hi.max(flat))));
    }
    let mut polyline = vec![ends.0];
    for (k, (c, (from, _))) in centers.iter().zip(&touch).enumerate() {
        let a = turned(lines[k].dir, lines[k + 1].dir);
        // Every degree or less, an even number of steps: the middle, where
        // the corner lies farthest from a circular target, is a point.
        let steps = 2 * ((a.abs().to_degrees() / 2.0 - 1e-9).ceil() as usize).max(1);
        let start = g2::sub(*from, *c);
        for i in 0..=steps {
            let angle = a * i as f64 / steps as f64;
            let (s, co) = angle.sin_cos();
            polyline.push(g2::add(
                *c,
                [start[0] * co - start[1] * s, start[0] * s + start[1] * co],
            ));
        }
    }
    polyline.push(ends.1);
    Ok((corners, polyline, flats))
}

/// The hits of one turn whose inside lies `offset` from the chain towards
/// the turn's inside.
pub(super) fn facet(turn: &Turn, offset: f64, limits: &Limits) -> Result<Faceted, String> {
    limits.check()?;
    let u0 = g2::unit(g2::sub(turn.before[1], turn.before[0]));
    let u1 = g2::unit(g2::sub(turn.after[1], turn.after[0]));
    let total = turned(u0, u1);
    turn_check(total)?;
    let sign = total.signum();
    let inward = |dir: P2| g2::scale(g2::perp(dir), sign);
    let phi0 = u0[1].atan2(u0[0]);
    let walls = (turn.before[0], turn.after[1]);
    let ends = (
        g2::add(turn.before[1], g2::scale(inward(u0), offset)),
        g2::add(turn.after[0], g2::scale(inward(u1), offset)),
    );
    let wall_lines = (
        Line {
            point: turn.before[1],
            dir: u0,
        },
        Line {
            point: turn.after[0],
            dir: u1,
        },
    );
    let lines_for = |count: usize, flat: &dyn Fn(usize) -> Line| {
        let mut lines = vec![wall_lines.0];
        lines.extend((1..count).map(flat));
        lines.push(wall_lines.1);
        lines
    };
    match &turn.target {
        Target::Arc { center, radius } => {
            let inside = radius - offset;
            if inside <= TOLERANCE {
                return Err(
                    "the turn's arc is not larger than the sheet's thickness on its inside: it \
                     has no inside radius"
                        .into(),
                );
            }
            let plan = plan_circular(inside, total, limits)?;
            let lines = lines_for(plan.count, &|k| {
                let phi = phi0 + total * k as f64 / plan.count as f64;
                Line {
                    point: g2::add(*center, g2::scale([phi.sin(), -phi.cos()], *radius * sign)),
                    dir: direction(phi),
                }
            });
            let (corners, formed, flats) =
                formed(&lines, walls, offset, limits.tooling, sign, ends)?;
            let start = g2::sub(ends.0, *center);
            let steps = ((total.abs().to_degrees() - 1e-9).ceil() as usize).max(2);
            let ideal = (0..=steps)
                .map(|i| {
                    let a = total * i as f64 / steps as f64;
                    let (s, c) = a.sin_cos();
                    g2::add(
                        *center,
                        [start[0] * c - start[1] * s, start[0] * s + start[1] * c],
                    )
                })
                .collect();
            Ok(Faceted {
                plan,
                corners,
                ideal,
                formed,
                flats,
            })
        }
        Target::Curve { curve, from, to } => {
            let samples = sampled(curve, *from, *to, u0, u1, total)?;
            let sign_t = (to - from).signum();
            let ideal: Vec<P2> = samples
                .points
                .iter()
                .zip(&samples.turns)
                .map(|(p, a)| g2::add(*p, g2::scale(inward(direction(phi0 + a)), offset)))
                .collect();
            let build = |count: usize| -> Result<Faceted, String> {
                let lines = lines_for(count, &|k| {
                    let want = total * k as f64 / count as f64;
                    Line {
                        point: station(curve, &samples, sign_t, want, u0),
                        dir: direction(phi0 + want),
                    }
                });
                let (corners, formed, flats) =
                    formed(&lines, walls, offset, limits.tooling, sign, ends)?;
                let deviation = hausdorff(&formed, &ideal);
                Ok(Faceted {
                    plan: Plan {
                        count,
                        angle: total / count as f64,
                        deviation,
                    },
                    corners,
                    ideal: ideal.clone(),
                    formed,
                    flats,
                })
            };
            if let Some(count) = limits.count {
                if count > MAX_CURVE_HITS {
                    return Err(format!(
                        "a turn along a curve other than an arc takes at most {MAX_CURVE_HITS} \
                         bends"
                    ));
                }
                return build(count.max(1));
            }
            let least = limits.least(total);
            for count in least..=MAX_CURVE_HITS {
                let made = build(count).map_err(|why| {
                    format!(
                        "{why}; fewer bends leave the formed inside profile farther than the \
                         Maximum Deviation of {} mm from the curve",
                        number(limits.deviation, 3)
                    )
                })?;
                if made.plan.deviation <= limits.deviation + 1e-12 {
                    return Ok(made);
                }
            }
            Err(too_many(limits, MAX_CURVE_HITS))
        }
    }
}

/// One piece of a profile, turned to run along its chain.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Piece {
    Line(P2, P2),
    Curve {
        curve: g2::Curve2,
        from: f64,
        to: f64,
    },
}

impl Piece {
    fn ends(&self) -> (P2, P2) {
        match self {
            Self::Line(a, b) => (*a, *b),
            Self::Curve { curve, from, to } => (curve.point(*from), curve.point(*to)),
        }
    }
    fn reversed(self) -> Self {
        match self {
            Self::Line(a, b) => Self::Line(b, a),
            Self::Curve { curve, from, to } => Self::Curve {
                curve,
                from: to,
                to: from,
            },
        }
    }
}

/// A sketch curve as a piece of a profile, as drawn: an arc or an
/// elliptical arc counter-clockwise from its start.
fn piece_of(curve: &g2::Curve2) -> Result<Piece, String> {
    match curve {
        g2::Curve2::Line { a, b } => Ok(Piece::Line(*a, *b)),
        g2::Curve2::Arc { start, end, .. } | g2::Curve2::EllipticalArc { start, end, .. } => {
            let end = if end <= start {
                end + std::f64::consts::TAU
            } else {
                *end
            };
            Ok(Piece::Curve {
                curve: curve.clone(),
                from: *start,
                to: end,
            })
        }
        g2::Curve2::Nurbs(_) if !curve.is_closed() => {
            let (from, to) = curve.domain();
            Ok(Piece::Curve {
                curve: curve.clone(),
                from,
                to,
            })
        }
        _ => Err(
            "a closed curve cannot be part of a bump bending's profile: the profile is lines \
             with curves between them"
                .into(),
        ),
    }
}

/// The pieces of a profile in the order its chain runs: joined end to end
/// in the order given (the first running away from the second), one chain,
/// lines at both ends and never two curves in a row.
pub(super) fn chain_of(curves: &[g2::Curve2]) -> Result<Vec<Piece>, String> {
    let near = |p: P2, q: P2| g2::dist(p, q) <= 1e-6;
    let mut pieces: Vec<Piece> = curves.iter().map(piece_of).collect::<Result<_, _>>()?;
    if pieces.is_empty() {
        return Err("a bump bending's profile needs lines and a curve between them".into());
    }
    if let Some(next) = pieces.get(1).map(Piece::ends) {
        let (a, _) = pieces[0].ends();
        if near(a, next.0) || near(a, next.1) {
            pieces[0] = pieces[0].clone().reversed();
        }
    }
    for i in 1..pieces.len() {
        let end = pieces[i - 1].ends().1;
        let (a, b) = pieces[i].ends();
        if near(b, end) && !near(a, end) {
            pieces[i] = pieces[i].clone().reversed();
        } else if !near(a, end) {
            return Err(
                "the profile's curves are not joined end to end as one chain: pick them one after \
                 another, in the order they run"
                    .into(),
            );
        }
    }
    let line = |k: usize| matches!(pieces.get(k), Some(Piece::Line(..)));
    if !line(0) || !line(pieces.len() - 1) {
        return Err(
            "the profile ends in a curve: each curve of a bump bending's profile lies between two \
             lines, the walls its bends turn between"
                .into(),
        );
    }
    if (1..pieces.len()).any(|k| !line(k) && !line(k - 1)) {
        return Err(
            "two curves follow each other in the profile: each curve lies between two lines".into(),
        );
    }
    Ok(pieces)
}

/// The hits a chain's corners take, the turns made and the chain's points
/// (its start, every corner, its end): a corner of two lines keeps its
/// place and takes the rules' radius; every curve becomes its hits'
/// virtual sharps. `offset` gives each turn's inside offset from the chain
/// by the turn's sign.
pub(super) fn faceted_chain(
    pieces: &[Piece],
    limits: &Limits,
    offset: &dyn Fn(f64) -> f64,
) -> Result<FacetedChain, String> {
    let mut points = vec![pieces[0].ends().0];
    let mut inside = Vec::new();
    let mut turns = Vec::new();
    for k in 1..pieces.len() {
        match (&pieces[k - 1], &pieces[k]) {
            (Piece::Line(_, b), Piece::Line(..)) => {
                points.push(*b);
                inside.push(None);
            }
            (Piece::Line(a, b), Piece::Curve { curve, from, to }) => {
                let Some(Piece::Line(c, e)) = pieces.get(k + 1) else {
                    unreachable!("chain_of puts a line after every curve");
                };
                let target = match curve {
                    g2::Curve2::Arc { center, radius, .. } => Target::Arc {
                        center: *center,
                        radius: *radius,
                    },
                    _ => Target::Curve {
                        curve: curve.clone(),
                        from: *from,
                        to: *to,
                    },
                };
                let turn = Turn {
                    before: [*a, *b],
                    after: [*c, *e],
                    target,
                };
                let u0 = g2::unit(g2::sub(*b, *a));
                let u1 = g2::unit(g2::sub(*e, *c));
                let made = facet(&turn, offset(turned(u0, u1)), limits)?;
                for corner in &made.corners {
                    points.push(*corner);
                    inside.push(Some(limits.tooling));
                }
                turns.push(made);
            }
            (Piece::Curve { .. }, Piece::Line(..)) => {}
            (Piece::Curve { .. }, Piece::Curve { .. }) => {
                unreachable!("chain_of refuses two curves in a row")
            }
        }
    }
    points.push(pieces[pieces.len() - 1].ends().1);
    if turns.is_empty() {
        return Err(
            "the profile has no curve between two lines: draw the turn as an arc or another \
             curve tangent to the lines beside it (a corner of two lines is a single bend: use \
             Contour Flange)"
                .into(),
        );
    }
    Ok((points, inside, turns))
}

/// What the turns are made of, told on the feature: each turn's hits, their
/// angle, the flats between them and the deviation; Manual's deviation past
/// the Maximum Deviation as a warning.
fn tell<K: Kernel>(ctx: &mut EvalContext<'_, K>, turns: &[Faceted], limits: &Limits) {
    for (i, made) in turns.iter().enumerate() {
        let lead = if turns.len() > 1 {
            format!("turn {}: ", i + 1)
        } else {
            String::new()
        };
        let plan = made.plan;
        let bends = if plan.count == 1 {
            "1 bend".to_owned()
        } else {
            format!("{} bends", plan.count)
        };
        let flats = match made.flats {
            Some((lo, hi)) if hi - lo <= 1e-6 => {
                format!(", {} mm flats between them", number(lo, 4))
            }
            Some((lo, hi)) => format!(
                ", flats of {} to {} mm between them",
                number(lo, 4),
                number(hi, 4)
            ),
            None => String::new(),
        };
        ctx.inform(format!(
            "{lead}{bends} of {}° each{flats}; the formed inside profile lies within {} mm of \
             the desired one",
            number(plan.angle.abs().to_degrees(), 4),
            number(plan.deviation, 3)
        ));
        if limits.count.is_some() && plan.deviation > limits.deviation + 1e-12 {
            ctx.warn(format!(
                "{lead}the {bends} leave the formed inside profile up to {} mm from the desired \
                 one, more than the Maximum Deviation of {} mm: use more bends, or Automatic",
                number(plan.deviation, 3),
                number(limits.deviation, 3)
            ));
        }
    }
}

pub(crate) fn bump_bend<K: Kernel>(
    d: &SheetBumpBendDef<f64>,
    ctx: &mut EvalContext<'_, K>,
) -> Result<FeatureOutput<K::Shape>, String> {
    if let Some(why) = values_refusal(
        d.width,
        d.tooling_radius,
        d.min_radius,
        d.count,
        d.max_angle,
        d.deviation,
    ) {
        return Err(why);
    }
    let limits = |rules_radius: f64| Limits {
        tooling: d.tooling_radius.unwrap_or(rules_radius),
        min_radius: d.min_radius,
        count: d.count.map(|n| n.round().max(1.0) as usize),
        max_angle: d.max_angle,
        deviation: d.deviation.unwrap_or(DEFAULT_DEVIATION),
    };
    if d.on_bend() {
        on_bend(d, ctx, &limits)
    } else {
        on_profile(d, ctx, &limits)
    }
}

/// A sketched profile's sheet.
fn on_profile<K: Kernel>(
    d: &SheetBumpBendDef<f64>,
    ctx: &mut EvalContext<'_, K>,
    limits: &dyn Fn(f64) -> Limits,
) -> Result<FeatureOutput<K::Shape>, String> {
    let (Some(rules_uid), Some(sketch_uid), Some(width)) = (d.rules, d.sketch, d.width) else {
        return Err(
            "a bump bending needs an existing bend of a sheet, or a sketched profile with sheet \
             rules and a distance"
                .into(),
        );
    };
    let (rules, version) = rules_of(ctx, rules_uid)?;
    let limits = limits(rules.bend_radius);
    let sketch = ctx.sketch(sketch_uid)?;
    let frame = sketch.frame;
    let mut drawn = Vec::with_capacity(d.curves.len());
    for id in &d.curves {
        drawn.push(
            crate::features::sketch::curve_of(&sketch.solved, *id)
                .ok_or("a curve of the bump bending's profile is no longer in its sketch")?
                .clone(),
        );
    }
    let pieces = chain_of(&drawn)?;
    let t = rules.thickness;
    // The inside of a turn from the chain: half the thickness for a centred
    // wall; the thickness where the turn goes towards the material (the
    // chain its outside: right of travel for Side 1, left for Side 2).
    let side = d.side;
    let offset = move |total: f64| match side {
        ContourSide::Center => t / 2.0,
        ContourSide::Right if total < 0.0 => t,
        ContourSide::Left if total > 0.0 => t,
        _ => 0.0,
    };
    let (points, inside, turns) = faceted_chain(&pieces, &limits, &offset)?;
    let contour = SheetContourDef::<f64> {
        rules: rules_uid,
        sketch: sketch_uid,
        curves: d.curves.clone(),
        width,
        side: d.side,
        reverse: d.reverse,
        radius: None,
        width2: None,
        symmetric: false,
        new_component: false,
    };
    let corners = inside.len();
    let chain = Chain {
        index: 0,
        points,
        arcs: vec![None; corners],
        inside,
        frame,
        width,
        behind: 0.0,
    };
    let state = chain_sheet(&contour, ctx, &rules, &version, chain)?;
    let mut output = publish(ctx, state, &rules, None)?;
    tell(ctx, &turns, &limits);
    if d.compare {
        let lift = |line: &[P2]| line.iter().map(|p| frame.point(*p)).collect::<Vec<_>>();
        output.inputs = Some(FeatureInputs {
            edges: turns
                .iter()
                .flat_map(|made| [lift(&made.ideal), lift(&made.formed)])
                .collect(),
            ..FeatureInputs::default()
        });
    }
    Ok(output)
}

/// The edge of a panel's chart that is the piece `piece`.
fn edge_of(
    state: &SheetState,
    panel: PanelId,
    piece: &CurvePieceRef,
) -> Result<MaterialEdge, String> {
    let patch = chart(state, panel)?;
    let mut found = patch
        .regions
        .iter()
        .flat_map(|r| &r.loops)
        .flat_map(|l| &l.edges)
        .filter(|e| &e.piece == piece);
    match (found.next(), found.next()) {
        (Some(edge), None) => Ok(edge.clone()),
        _ => Err(
            "a wall beside the bend no longer meets it along one straight edge: the bend cannot \
             be replaced by bump bends"
                .into(),
        ),
    }
}

/// The wall `panel` run on past its edge `piece` by `reach` in its plane:
/// a strip of the edge's length united with the panel (the generated curves
/// `slot` to `slot + 3`); its new edge, `slot + 2`. Its own edge when the
/// reach is none.
fn run_on<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    state: &mut SheetState,
    panel: PanelId,
    piece: &CurvePieceRef,
    reach: f64,
    slot: u32,
) -> Result<CurvePieceRef, String> {
    if reach <= TOLERANCE {
        return Ok(piece.clone());
    }
    let edge = edge_of(state, panel, piece)?;
    let (a, b) = line(&edge)?;
    // Outward: right of the edge's direction (the material lies on the
    // left of every loop, `develop::orient`).
    let along = g2::unit(g2::sub(b, a));
    let out = g2::scale([along[1], -along[0]], reach);
    let (a2, b2) = (g2::add(a, out), g2::add(b, out));
    let mut strip = region(
        ctx.uid,
        slot,
        vec![
            SegmentGeometry::Line { start: b, end: a },
            SegmentGeometry::Line { start: a, end: a2 },
            SegmentGeometry::Line { start: a2, end: b2 },
            SegmentGeometry::Line { start: b2, end: b },
        ],
    )?;
    super::develop::orient(&mut strip)?;
    let domain = SheetDomainRef::Panel(panel);
    let count = chart(state, panel)?.regions.len();
    trim_with_lineage(
        ctx,
        state,
        &[domain],
        SheetTrimOperation::Union,
        &[strip],
        &[Isometry2::IDENTITY],
        Some(domain),
    )?;
    if chart(state, panel)?.regions.len() > count {
        return Err("a wall beside the bend does not run on to the first bump bend".into());
    }
    Ok(generated(ctx.uid, slot + 2))
}

/// An existing bend replaced by its hits.
fn on_bend<K: Kernel>(
    d: &SheetBumpBendDef<f64>,
    ctx: &mut EvalContext<'_, K>,
    limits: &dyn Fn(f64) -> Limits,
) -> Result<FeatureOutput<K::Shape>, String> {
    let (Some(body), Some(id)) = (d.body, d.bend) else {
        return Err("a bump bending's bend needs its sheet body".into());
    };
    let (mut state, rules) = read(ctx, body)?;
    super::overlay_refusal(ctx, &state, "Bump Bending")?;
    let limits = limits(rules.bend_radius);
    let bend =
        state.bends.iter().find(|b| b.id == id).cloned().ok_or(
            "the bend this bump bending replaces is no longer in the sheet: pick it again",
        )?;
    if state.opened.iter().any(|o| o.bend == id) {
        return Err(
            "the bend is open (unfolded) at this point of the timeline: refold it before \
             replacing it with bump bends"
                .into(),
        );
    }
    if bend.lattice.is_some() {
        return Err(
            "a kerf bend is cut through instead of bent: it cannot be replaced by bump bends"
                .into(),
        );
    }
    let (SheetDomainRef::Panel(fixed), SheetDomainRef::Panel(moving)) =
        (bend.stationary.domain, bend.moving.domain)
    else {
        return Err(
            "the bend does not lie between two flat walls (it follows another bend at once): it \
             cannot be replaced by bump bends"
                .into(),
        );
    };
    let flat = |panel: PanelId| -> Result<(), String> {
        plane(chart(&state, panel)?).map(|_| ()).map_err(|_| {
            "a wall beside the bend is not flat: the bend cannot be replaced by bump bends"
                .to_string()
        })
    };
    flat(fixed)?;
    flat(moving)?;
    let strip = SheetDomainRef::Bend(id);
    let seams = state
        .joins
        .iter()
        .filter(|p| p.first.boundary.domain == strip || p.second.boundary.domain == strip)
        .count();
    if seams != 2 {
        return Err(
            "holes or cut windows interrupt the bend's lines: the bend cannot be replaced by bump \
             bends"
                .into(),
        );
    }
    // The bend's section in its own plane: the centre at the origin, the
    // turn beginning at (R, 0) running along +y and turning
    // counter-clockwise by the bend's angle.
    let inside = bend.radius;
    let total = bend.signed_angle.abs();
    turn_check(total)?;
    let long = 2.0 * inside + 1.0;
    let end = [inside * total.cos(), inside * total.sin()];
    let along = [-total.sin(), total.cos()];
    let section = Turn {
        before: [[inside, -long], [inside, 0.0]],
        after: [end, g2::add(end, g2::scale(along, long))],
        target: Target::Arc {
            center: [0.0, 0.0],
            radius: inside,
        },
    };
    let made = facet(&section, 0.0, &limits)?;
    let count = made.plan.count;
    let angle = bend.signed_angle / count as f64;
    let reach = (inside - limits.tooling) * (angle.abs() / 2.0).tan();
    let cylinder = bend.folded_embedding.clone();
    // The bend goes: its strip, its record, its seams.
    state.bends.retain(|b| b.id != id);
    state.charts.retain(|p| p.domain != strip);
    state
        .joins
        .retain(|p| p.first.boundary.domain != strip && p.second.boundary.domain != strip);
    state.lineage.retain(|l| l.boundary.domain != strip);
    let fixed_edge = run_on(ctx, &mut state, fixed, &bend.stationary.piece, reach, 0)?;
    let moving_edge = run_on(ctx, &mut state, moving, &bend.moving.piece, reach, 4)?;
    let metrics = BendMetrics::new(angle, Some(limits.tooling), &rules)?;
    let uid = ctx.uid;
    let mut panel = fixed;
    let mut edge = fixed_edge;
    for k in 0..count {
        let slot = k as u32;
        let current = edge_of(&state, panel, &edge)?;
        let (a, b) = line(&current)?;
        let reference = BoundaryRef {
            panel,
            curve: edge.curve.clone(),
            piece: Some(edge.piece),
            range: None,
            at: None,
        };
        let port = port_frame_between(&state, &reference, a, b)?;
        let stationary = side(chart(&state, panel)?, &edge, port.to_operation)?;
        let constructed = construction(&port, 0.0, 0.0, &metrics);
        if k + 1 < count {
            let next = slot + 1;
            let patch = SheetPatch {
                domain: SheetDomainRef::Panel(PanelId {
                    feature: uid,
                    slot: next,
                }),
                regions: vec![rectangle(
                    uid,
                    50 + 100 * next,
                    [0.0, 0.0],
                    [2.0 * reach, port.width],
                )?],
                embedding: constructed.moving,
            };
            let moving_side = side(
                &patch,
                &generated(uid, 53 + 100 * next),
                Isometry2::IDENTITY,
            )?;
            add_bend_strip(
                ctx,
                &mut state,
                &metrics,
                constructed.cylinder,
                vec![stationary],
                vec![moving_side],
                port.width,
                None,
                slot,
            )?;
            state.charts.push(patch);
            panel = PanelId {
                feature: uid,
                slot: next,
            };
            edge = generated(uid, 51 + 100 * next);
        } else {
            // The last hit closes on the wall after the bend, run on.
            let wall = chart(&state, moving)?.clone();
            let (wall_frame, parity) = plane(&wall)?;
            let far = edge_of(&state, moving, &moving_edge)?;
            let (a, b) = line(&far)?;
            let (a, b) = (wall_frame.point(a), wall_frame.point(b));
            let SheetEmbedding::Plane {
                front_frame: expected,
                front_to_back_sign,
            } = &constructed.moving
            else {
                unreachable!("a bend's moving side is a plane")
            };
            let close = 1e-6 * (1.0 + inside + port.width);
            let end = add(expected.origin, scale(port.e, port.width));
            if !((distance(a, expected.origin) <= close && distance(b, end) <= close)
                || (distance(b, expected.origin) <= close && distance(a, end) <= close))
                || dot(
                    scale(wall_frame.normal(), parity.sign()),
                    scale(expected.normal(), front_to_back_sign.sign()),
                ) < 1.0 - 1e-9
            {
                return Err(
                    "the bump bends do not meet the wall after the bend where it lies: the bend's \
                     walls do not stand as its angle and radius place them"
                        .into(),
                );
            }
            let axial = Isometry2 {
                origin: [0.0, dot(sub(wall_frame.origin, expected.origin), port.e)],
                x_axis: [0.0, dot(wall_frame.x_axis, port.e)],
                y_axis: [0.0, dot(wall_frame.y_axis, port.e)],
            };
            let moving_side = side(&wall, &moving_edge, axial)?;
            add_bend_strip(
                ctx,
                &mut state,
                &metrics,
                constructed.cylinder,
                vec![stationary],
                vec![moving_side],
                port.width,
                None,
                slot,
            )?;
        }
    }
    let mut output = publish(ctx, state, &rules, None)?;
    tell(ctx, std::slice::from_ref(&made), &limits);
    if d.compare {
        // The section at the bend's axial start, in the body's coordinates.
        let lift = |line: &[P2]| {
            line.iter()
                .map(|p| {
                    add(
                        cylinder.centre,
                        add(
                            scale(cylinder.radial_start, p[0]),
                            scale(cylinder.angular_direction, p[1]),
                        ),
                    )
                })
                .collect::<Vec<_>>()
        };
        output.inputs = Some(FeatureInputs {
            edges: vec![lift(&made.ideal), lift(&made.formed)],
            ..FeatureInputs::default()
        });
    }
    Ok(output)
}

#[cfg(test)]
#[path = "bump_tests.rs"]
mod tests;
