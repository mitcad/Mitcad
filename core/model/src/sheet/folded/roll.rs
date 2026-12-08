// SPDX-License-Identifier: MIT
//! Contour Roll (mitcad#3126): an open profile of sketch lines and arcs
//! turned about a sketch line of the same sketch into a rolled sheet.
//!
//! - **Profile.** The curves joined end to end are the sheet's surface on
//!   the rules' reference side; the material lies the rules' thickness on
//!   the chosen side of it (seen from the sketch's front), as a Contour
//!   Flange's chain. A corner between two lines is the virtual sharp of a
//!   bend of the rules' radius (or the feature's), the lines set back from
//!   it as a Contour Flange's are; arcs are taken as drawn and must run on
//!   tangent to the pieces beside them.
//! - **Body.** The section (the profile, its offset by the thickness and
//!   the two ends) turned about the axis by the rolled angle, by the
//!   kernel's revolve; a full turn is opened at the sketch's plane by the
//!   seam's gap (default the thickness, measured at the neutral radius).
//!   The roll turns towards the sketch's front (Reverse: its back).
//! - **Sheet.** One panel whose chart is the rolled blank
//!   ([`RolledEmbedding`]): across it the profile developed (lines at
//!   their length, arcs at the rules' K-factor from their inside), along
//!   it the rolled angle at the neutral radius of the unroll method: the
//!   K-factor's (the mean distance from the axis of the profile's neutral
//!   line), a given neutral radius, or a given developed length. Each arc
//!   is a bend line of the Flat Pattern. The chart's curves are `g50`
//!   (along the profile's start), `g51` (the roll's end), `g52` (along the
//!   profile's end) and `g53` (the roll's start).
//!
//! - **Joined** (mitcad#3216). With a body, the profile is one line along a
//!   free straight edge of a flat face of that sheet, on the edge's end
//!   face from one end of the edge to the other, and the rules are the
//!   sheet's. The roll leaves the edge along the sketch's normal (Reverse:
//!   against it): where that turns the face's outward direction, a bend of
//!   the rules' radius (the feature's) starts at the edge, the face keeping
//!   all its material, and the roll keeps its drawn shape but is moved
//!   across the edge so that it starts on the bend's far tangent line;
//!   where it does not, the roll starts on the edge itself, a plain seam.
//!   The roll's material must carry on the face's (its front the face's
//!   front). The sheet takes the bend and the roll's chart, seamed to the
//!   edge; its body is the sheet with the bend built by the sheet
//!   construction joined with the revolved roll. Its Flat Pattern, from a
//!   flat face, lays the roll's blank in the plane touching it at its
//!   start ([`develop_joined`]).
//!
//! Other sheet metal features and ordinary features do not change the
//! sheet yet: they are refused in words, and the feature is edited.

use std::f64::consts::TAU;

use mitcad_vec3::{add, dot, norm, scale, sub};

use super::bends::{BendMetrics, PortFrame, construction, port_frame_between};
use super::*;
use crate::features::sheet_contour::{ContourSide, rules_of};
use crate::features::sheet_contour_roll::{FULL_TURN, RollUnroll, SheetContourRollDef};
use crate::kernel::{Axis, RevolveSpec};
use crate::profile::{ProfileLoop, ProfileRegion, ProfileSegment};
use crate::sketch::geometry::Curve2;
use crate::topo::{RegionKey, SegmentKey};

type P2 = [f64; 2];

/// The chart's first curve (`g50`).
const CHART_CURVES: u32 = 50;

/// Ends of curves this near are joined; a turn this small between pieces is
/// none (they run on tangent).
const JOINED: f64 = 1e-6;
const TANGENT: f64 = 1e-6;

fn sub2(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn add2(a: P2, b: P2) -> P2 {
    [a[0] + b[0], a[1] + b[1]]
}

fn scale2(a: P2, s: f64) -> P2 {
    [a[0] * s, a[1] * s]
}

fn dot2(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross2(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn len2(a: P2) -> f64 {
    a[0].hypot(a[1])
}

fn left(a: P2) -> P2 {
    [-a[1], a[0]]
}

fn unit2(a: P2) -> Option<P2> {
    let l = len2(a);
    (l > 1e-12).then(|| scale2(a, 1.0 / l))
}

/// A piece of the profile: a line, or an arc about `c` of radius `rho`
/// from the angle `start` turning through `sweep` (counter-clockwise
/// positive).
#[derive(Debug, Clone, Copy)]
enum Piece {
    Line {
        a: P2,
        b: P2,
    },
    Arc {
        c: P2,
        rho: f64,
        start: f64,
        sweep: f64,
    },
}

impl Piece {
    fn on_arc(c: P2, rho: f64, angle: f64) -> P2 {
        let (s, co) = angle.sin_cos();
        [c[0] + rho * co, c[1] + rho * s]
    }

    fn start(&self) -> P2 {
        match *self {
            Piece::Line { a, .. } => a,
            Piece::Arc { c, rho, start, .. } => Self::on_arc(c, rho, start),
        }
    }

    fn end(&self) -> P2 {
        match *self {
            Piece::Line { b, .. } => b,
            Piece::Arc {
                c,
                rho,
                start,
                sweep,
            } => Self::on_arc(c, rho, start + sweep),
        }
    }

    /// The unit direction of travel at the fraction `f` along the piece.
    fn direction(&self, f: f64) -> P2 {
        match *self {
            Piece::Line { a, b } => unit2(sub2(b, a)).unwrap_or([1.0, 0.0]),
            Piece::Arc { start, sweep, .. } => {
                let (s, c) = (start + f * sweep).sin_cos();
                let turn = if sweep < 0.0 { -1.0 } else { 1.0 };
                [-s * turn, c * turn]
            }
        }
    }

    fn length(&self) -> f64 {
        match *self {
            Piece::Line { a, b } => len2(sub2(b, a)),
            Piece::Arc { rho, sweep, .. } => rho * sweep.abs(),
        }
    }

    fn reversed(&self) -> Piece {
        match *self {
            Piece::Line { a, b } => Piece::Line { a: b, b: a },
            Piece::Arc {
                c,
                rho,
                start,
                sweep,
            } => Piece::Arc {
                c,
                rho,
                start: start + sweep,
                sweep: -sweep,
            },
        }
    }

    /// Whether the side `material_left` of an arc's travel is towards its
    /// centre.
    fn towards_centre(sweep: f64, material_left: bool) -> bool {
        material_left == (sweep > 0.0)
    }

    /// The piece moved `d` to the left (`to_left`) or the right of its
    /// travel; none where an arc's radius would vanish.
    fn offset(&self, d: f64, to_left: bool) -> Option<Piece> {
        match *self {
            Piece::Line { a, b } => {
                let n = left(unit2(sub2(b, a))?);
                let n = if to_left { n } else { scale2(n, -1.0) };
                Some(Piece::Line {
                    a: add2(a, scale2(n, d)),
                    b: add2(b, scale2(n, d)),
                })
            }
            Piece::Arc {
                c,
                rho,
                start,
                sweep,
            } => {
                let rho = if Self::towards_centre(sweep, to_left) {
                    rho - d
                } else {
                    rho + d
                };
                (rho > TOLERANCE).then_some(Piece::Arc {
                    c,
                    rho,
                    start,
                    sweep,
                })
            }
        }
    }

    /// The least first coordinate of the piece (its distance from the axis
    /// in the half-plane).
    fn least_r(&self) -> f64 {
        let ends = self.start()[0].min(self.end()[0]);
        match *self {
            Piece::Line { .. } => ends,
            Piece::Arc {
                c,
                rho,
                start,
                sweep,
            } => {
                // Through the direction -r (the angle pi), the arc's least.
                let (lo, hi) = if sweep >= 0.0 {
                    (start, start + sweep)
                } else {
                    (start + sweep, start)
                };
                let k = ((lo - std::f64::consts::PI) / TAU).ceil();
                let through = std::f64::consts::PI + k * TAU;
                if through <= hi {
                    ends.min(c[0] - rho)
                } else {
                    ends
                }
            }
        }
    }

    fn geometry(&self) -> SegmentGeometry {
        match *self {
            Piece::Line { a, b } => SegmentGeometry::Line { start: a, end: b },
            Piece::Arc {
                c,
                rho,
                start,
                sweep,
            } => {
                let (from, to) = if sweep >= 0.0 {
                    (start, start + sweep)
                } else {
                    (start + sweep, start)
                };
                SegmentGeometry::Arc {
                    center: c,
                    radius: rho,
                    start_angle: from,
                    end_angle: to,
                }
            }
        }
    }
}

/// The profile's curves as pieces in sketch coordinates, each turned to run
/// on from the one before it: the first runs away from the second.
fn chain(
    solved: &crate::sketch::solve::Solved,
    curves: &[crate::ids::EntityUid],
) -> Result<Vec<Piece>, String> {
    let mut pieces = Vec::with_capacity(curves.len());
    for id in curves {
        match crate::features::sketch::curve_of(solved, *id) {
            Some(Curve2::Line { a, b }) => pieces.push(Piece::Line { a: *a, b: *b }),
            Some(Curve2::Arc {
                center,
                radius,
                start,
                end,
            }) => {
                let mut sweep = end - start;
                if sweep <= 0.0 {
                    sweep += TAU;
                }
                pieces.push(Piece::Arc {
                    c: *center,
                    rho: *radius,
                    start: *start,
                    sweep,
                });
            }
            Some(_) => {
                return Err(
                    "a curve of the profile is not a line or an arc: a contour roll's profile is \
                     made of lines and arcs joined end to end"
                        .into(),
                );
            }
            None => return Err("a curve of the profile is no longer in its sketch".into()),
        }
    }
    if pieces.iter().any(|p| p.length() <= TOLERANCE) {
        return Err("a curve of the profile has no length".into());
    }
    let near = |p: P2, q: P2| len2(sub2(p, q)) <= JOINED;
    if let [first, second, ..] = pieces.as_slice() {
        let (first, second) = (*first, *second);
        if near(first.start(), second.start()) || near(first.start(), second.end()) {
            pieces[0] = first.reversed();
        }
    }
    for i in 1..pieces.len() {
        let end = pieces[i - 1].end();
        if near(pieces[i].end(), end) && !near(pieces[i].start(), end) {
            pieces[i] = pieces[i].reversed();
        } else if !near(pieces[i].start(), end) {
            return Err(
                "the profile's curves are not joined end to end in the order they are picked"
                    .into(),
            );
        }
    }
    Ok(pieces)
}

/// Sketch coordinates to the half-plane's `[r, h]`: `r` from the axis
/// towards the profile, `h` along the axis line.
struct HalfPlane {
    origin: P2,
    r: P2,
    h: P2,
    /// The map turns the sketch over (left and right swap).
    flipped: bool,
}

impl HalfPlane {
    fn point(&self, p: P2) -> P2 {
        let d = sub2(p, self.origin);
        [dot2(d, self.r), dot2(d, self.h)]
    }

    fn angle(&self, a: f64) -> f64 {
        let (s, c) = a.sin_cos();
        let v = [c, s];
        dot2(v, self.h).atan2(dot2(v, self.r))
    }

    fn piece(&self, p: &Piece) -> Piece {
        match *p {
            Piece::Line { a, b } => Piece::Line {
                a: self.point(a),
                b: self.point(b),
            },
            Piece::Arc {
                c,
                rho,
                start,
                sweep,
            } => Piece::Arc {
                c: self.point(c),
                rho,
                start: self.angle(start),
                sweep: if self.flipped { -sweep } else { sweep },
            },
        }
    }
}

/// The profile with a bend of the inside radius `radius` at every corner
/// between two lines (the corner its virtual sharp, the lines set back from
/// it as a Contour Flange's are); a corner beside an arc is refused.
fn with_bends(
    pieces: &[Piece],
    material_left: bool,
    t: f64,
    radius: f64,
) -> Result<Vec<Piece>, String> {
    let n = pieces.len();
    let mut start_trim = vec![0.0; n];
    let mut end_trim = vec![0.0; n];
    let mut bends: Vec<Option<(f64, f64)>> = vec![None; n.saturating_sub(1)];
    for j in 0..n.saturating_sub(1) {
        let a = pieces[j].direction(1.0);
        let b = pieces[j + 1].direction(0.0);
        let turn = dot2(a, b).clamp(-1.0, 1.0).acos();
        if turn <= TANGENT {
            continue;
        }
        let (Piece::Line { .. }, Piece::Line { .. }) = (pieces[j], pieces[j + 1]) else {
            return Err(
                "the profile turns a corner beside an arc: an arc must run on tangent to the \
                 curves beside it (corners between two lines become bends)"
                    .into(),
            );
        };
        if turn >= std::f64::consts::PI - TANGENT {
            return Err("the profile turns back on itself where two of its lines meet".into());
        }
        let signed = if cross2(a, b) > 0.0 { turn } else { -turn };
        // Turning towards the material, the profile is the bend's outside.
        let outside = Piece::towards_centre(signed, material_left);
        let rho = if outside { radius + t } else { radius };
        let setback = rho * (turn / 2.0).tan();
        end_trim[j] = setback;
        start_trim[j + 1] = setback;
        bends[j] = Some((rho, signed));
    }
    let mut out = Vec::with_capacity(2 * n);
    for (i, piece) in pieces.iter().enumerate() {
        let piece = match *piece {
            Piece::Line { a, b } => {
                let length = len2(sub2(b, a));
                let rest = length - start_trim[i] - end_trim[i];
                if rest <= TOLERANCE {
                    return Err(format!(
                        "a line of the profile ({length:.4} mm) is not longer than the setbacks \
                         of its bends ({:.4} mm): make it longer or the bend radius smaller",
                        start_trim[i] + end_trim[i]
                    ));
                }
                let d = scale2(sub2(b, a), 1.0 / length);
                Piece::Line {
                    a: add2(a, scale2(d, start_trim[i])),
                    b: sub2(b, scale2(d, end_trim[i])),
                }
            }
            arc => arc,
        };
        out.push(piece);
        if let Some(Some((rho, signed))) = bends.get(i) {
            let p = piece.end();
            let d = piece.direction(1.0);
            let towards = if *signed > 0.0 {
                left(d)
            } else {
                scale2(left(d), -1.0)
            };
            let c = add2(p, scale2(towards, *rho));
            let v = sub2(p, c);
            out.push(Piece::Arc {
                c,
                rho: *rho,
                start: v[1].atan2(v[0]),
                sweep: *signed,
            });
        }
    }
    Ok(out)
}

/// The inside radius of an arc of the front (`material_left` the side of
/// the material behind it).
fn inside_radius(rho: f64, sweep: f64, material_left: bool, t: f64) -> f64 {
    if Piece::towards_centre(sweep, material_left) {
        rho - t
    } else {
        rho
    }
}

/// The section turned into the body: the front, its end, the back run
/// backwards, its start.
fn section(front: &[Piece], back: &[Piece]) -> Result<ProfileRegion, String> {
    let mut geometry: Vec<SegmentGeometry> = front.iter().map(Piece::geometry).collect();
    let (front_start, front_end) = (front[0].start(), front[front.len() - 1].end());
    let (back_start, back_end) = (back[0].start(), back[back.len() - 1].end());
    geometry.push(SegmentGeometry::Line {
        start: front_end,
        end: back_end,
    });
    geometry.extend(back.iter().rev().map(|p| p.reversed().geometry()));
    geometry.push(SegmentGeometry::Line {
        start: back_start,
        end: front_start,
    });
    let unmade = || "the contour roll's section could not be made".to_owned();
    let segments: Vec<ProfileSegment> = geometry
        .into_iter()
        .enumerate()
        .map(|(j, geometry)| {
            let key: SegmentKey = format!("c{}", j + 1).parse().map_err(|_| unmade())?;
            Ok(ProfileSegment { key, geometry })
        })
        .collect::<Result<_, String>>()?;
    let key = RegionKey::new(segments.iter().map(|s| s.key.clone())).ok_or_else(unmade)?;
    Ok(ProfileRegion {
        key,
        loops: vec![ProfileLoop { segments }],
    })
}

/// `∫ r du` over a front piece developed across the blank, `r` the
/// distance from the axis of the profile's neutral line: on a line the
/// K-factor through the sheet from the side facing the axis, on an arc the
/// arc's neutral radius about its centre. With the piece's developed width.
fn neutral_moment(piece: &Piece, material_left: bool, t: f64, k: f64) -> (f64, f64) {
    match *piece {
        Piece::Line { a, b } => {
            let length = len2(sub2(b, a));
            let d = scale2(sub2(b, a), 1.0 / length);
            let n = if material_left {
                left(d)
            } else {
                scale2(left(d), -1.0)
            };
            // The back farther from the axis: the front is the roll's
            // inside.
            let depth = if n[0] >= 0.0 { k * t } else { (1.0 - k) * t };
            let ra = a[0] + n[0] * depth;
            let rb = b[0] + n[0] * depth;
            (length * (ra + rb) / 2.0, length)
        }
        Piece::Arc {
            c,
            rho,
            start,
            sweep,
        } => {
            let neutral = inside_radius(rho, sweep, material_left, t) + k * t;
            let width = neutral * sweep.abs();
            let sign = if sweep < 0.0 { -1.0 } else { 1.0 };
            let moment =
                c[0] * width + neutral * neutral * sign * ((start + sweep).sin() - start.sin());
            (moment, width)
        }
    }
}

pub(crate) fn contour_roll<K: Kernel>(
    d: &SheetContourRollDef<f64>,
    ctx: &mut EvalContext<'_, K>,
) -> Result<FeatureOutput<K::Shape>, String> {
    let (rules, rules_version) = rules_of(ctx, d.rules)?;
    let t = rules.thickness;
    let k = super::curved::rolled_k(&rules)?;
    // The sheet the roll joins (mitcad#3216), of the same rules.
    let base = d
        .body
        .map(|body| joined_sheet(ctx, body, d.rules, &rules))
        .transpose()?;
    if base.is_some() && d.angle >= FULL_TURN {
        return Err(
            "a contour roll joined to a sheet turns less than a full turn: a full turn would \
             close on the sheet it starts from"
                .into(),
        );
    }
    let sketch = ctx.sketch(d.sketch)?;
    if sketch.developed.is_some() {
        return Err(
            "the profile's sketch lies on a curved face: a contour roll's profile lies in a \
             sketch plane"
                .into(),
        );
    }
    if d.curves.is_empty() {
        return Err("a contour roll needs a profile of at least one sketch line or arc".into());
    }
    let (a0, a1) = match crate::features::sketch::curve_of(&sketch.solved, d.axis) {
        Some(Curve2::Line { a, b }) => (*a, *b),
        Some(_) => {
            return Err("the axis is not a line: a contour roll turns about a sketch line".into());
        }
        None => return Err("the axis is no longer in the profile's sketch".into()),
    };
    let h = unit2(sub2(a1, a0)).ok_or("the axis line has no length")?;
    let drawn = chain(&sketch.solved, &d.curves)?;
    // Joined: one line along a free straight edge of the sheet.
    let edge = match &base {
        None => None,
        Some(state) => {
            let [line @ Piece::Line { .. }] = drawn.as_slice() else {
                return Err(
                    "a contour roll joined to a sheet has a profile of one line, along the \
                     sheet's edge"
                        .into(),
                );
            };
            let (a, b) = (
                sketch.frame.point(line.start()),
                sketch.frame.point(line.end()),
            );
            Some(edge_of(state, t, a, b)?)
        }
    };
    // The axis' side the profile lies on: towards its point farthest from
    // the axis line.
    let off = |p: P2| cross2(h, sub2(p, a0));
    let farthest = drawn
        .iter()
        .flat_map(|p| [p.start(), p.end()])
        .map(off)
        .fold(0.0_f64, |m, v| if v.abs() > m.abs() { v } else { m });
    if farthest.abs() <= TOLERANCE {
        return Err(
            "the profile lies on the axis: a contour roll turns a profile beside its axis".into(),
        );
    }
    let r = if farthest > 0.0 {
        left(h)
    } else {
        scale2(left(h), -1.0)
    };
    let half = HalfPlane {
        origin: a0,
        r,
        h,
        flipped: cross2(r, h) < 0.0,
    };
    let profile: Vec<Piece> = drawn.iter().map(|p| half.piece(p)).collect();
    // The material's side of the profile in the half-plane.
    let material_left = (d.side == ContourSide::Left) != half.flipped;
    let radius = d.radius.unwrap_or(rules.bend_radius);
    if !(radius.is_finite() && radius > TOLERANCE) {
        return Err("the bends between the profile's lines need a positive bend radius".into());
    }
    let profile = with_bends(&profile, material_left, t, radius)?;
    for piece in &profile {
        if let Piece::Arc { rho, sweep, .. } = *piece
            && inside_radius(rho, sweep, material_left, t) <= TOLERANCE
        {
            return Err(
                "an arc of the profile is tighter than the sheet's thickness: where the material \
                 lies inside an arc, its radius must be more than the thickness"
                    .into(),
            );
        }
    }
    let offset = profile
        .iter()
        .map(|p| p.offset(t, material_left))
        .collect::<Option<Vec<_>>>()
        .ok_or("an arc of the profile is tighter than the sheet's thickness")?;
    // The front and the side the material lies on from it.
    let front_is_profile = rules.reference_side == SheetReferenceSide::Front;
    let (front, back, front_left) = if front_is_profile {
        (profile, offset, material_left)
    } else {
        (offset, profile, !material_left)
    };
    if front.iter().chain(&back).any(|p| p.least_r() <= TOLERANCE) {
        return Err(
            "the sheet would reach the axis: a contour roll's profile and its thickness lie on \
             one side of the axis"
                .into(),
        );
    }
    // Across the blank: the profile developed.
    let mut moment = 0.0;
    let mut width = 0.0;
    let mut pieces = Vec::with_capacity(front.len());
    for piece in &front {
        let (m, w) = neutral_moment(piece, front_left, t, k);
        let (centre, sweep) = match *piece {
            Piece::Arc { c, sweep, .. } => (Some(c), sweep),
            Piece::Line { .. } => (None, 0.0),
        };
        pieces.push(RolledPiece {
            start: piece.start(),
            end: piece.end(),
            centre,
            sweep,
            from: width,
            to: width + w,
        });
        moment += m;
        width += w;
    }
    if width <= TOLERANCE {
        return Err("the profile has no length".into());
    }
    // Along the blank: the rolled angle at the unroll method's radius.
    let full = d.angle >= FULL_TURN;
    let gap = if full { d.gap.unwrap_or(t) } else { 0.0 };
    let neutral_radius = match d.unroll {
        RollUnroll::KFactor => moment / width,
        RollUnroll::NeutralRadius => d
            .neutral_radius
            .ok_or("the Neutral Radius unroll method needs the neutral radius")?,
        RollUnroll::DevelopedLength => {
            let length = d
                .developed_length
                .ok_or("the Developed Length unroll method needs the developed length")?;
            if full {
                (length + gap) / TAU
            } else {
                length / d.angle
            }
        }
    };
    if !(neutral_radius.is_finite() && neutral_radius > TOLERANCE) {
        return Err("the roll's neutral radius must be positive".into());
    }
    let turned = if full {
        TAU - gap / neutral_radius
    } else {
        d.angle
    };
    if turned <= 1e-6 {
        return Err("the seam's gap takes up the whole turn: make it smaller".into());
    }
    let length = turned * neutral_radius;
    // In the model: the half-plane where the roll starts is the sketch's,
    // the roll turning towards its front (Reverse: its back).
    let frame = sketch.frame;
    let world = |v: P2| -> [f64; 3] {
        std::array::from_fn(|i| v[0] * frame.x_axis[i] + v[1] * frame.y_axis[i])
    };
    let centre = frame.point(a0);
    let axis = world(h);
    let radial_start = world(r);
    let normal = frame.normal();
    let angular_direction = if d.reverse {
        normal.map(|v| -v)
    } else {
        normal
    };
    // Joined (mitcad#3216): the roll moved from where it is drawn to where
    // the join puts its start.
    let in_model = |q: P2| add(add(centre, scale(radial_start, q[0])), scale(axis, q[1]));
    let join = edge
        .map(|edge| {
            placed(
                edge,
                &rules,
                d.radius,
                angular_direction,
                in_model(front[0].start()),
                in_model(back[0].start()),
            )
        })
        .transpose()?;
    let centre = match &join {
        Some(join) => add(centre, join.shift),
        None => centre,
    };
    let region = section(&front, &back)?;
    let shape = ctx
        .kernel
        .revolve(&RevolveSpec {
            feature: ctx.uid,
            frame: SketchFrame {
                origin: centre,
                x_axis: radial_start,
                y_axis: axis,
            },
            regions: std::slice::from_ref(&region),
            axis: Axis {
                origin: centre,
                direction: mitcad_vec3::cross(radial_start, angular_direction),
            },
            angle1: turned,
            angle2: None,
            target: None,
        })
        .map_err(|e| {
            format!(
                "the contour roll's body could not be built: {}",
                crate::notice::user_message(&e.to_string())
            )
        })?;
    ctx.inform(format!(
        "rolled at a neutral radius of {neutral_radius:.3} mm: the blank is {length:.3} mm long \
         and {width:.3} mm wide"
    ));
    let uid = ctx.uid;
    let owner = ctx
        .env
        .features
        .iter()
        .find(|f| f.uid == uid)
        .ok_or("the contour roll is not in the timeline")?
        .component;
    let mut blank = rectangle(uid, CHART_CURVES, [0.0, 0.0], [length, width])?;
    super::develop::orient(&mut blank)?;
    let domain = SheetDomainRef::Panel(PanelId {
        feature: uid,
        slot: 0,
    });
    let rolled = SheetPatch {
        domain,
        regions: vec![blank],
        embedding: SheetEmbedding::Rolled(RolledEmbedding {
            centre,
            axis,
            radial_start,
            angular_direction,
            angle_extent: turned,
            neutral_radius,
            pieces,
            material_left: front_left,
            k_factor: k,
        }),
    };
    let mut output = FeatureOutput::default();
    // Joined (mitcad#3216): the sheet takes the roll and the join, its body
    // the roll joined to it.
    if let (Some(mut state), Some(join)) = (base, join) {
        // The roll's chart y along the edge's axial coordinate: its start
        // at the end of the edge it lies at, its width the edge's (they
        // agree to within the edge's tolerance, [`edge_of`]).
        let line = &drawn[0];
        let port = &join.edge.port;
        let along = dot(
            sub(frame.point(line.end()), frame.point(line.start())),
            port.e,
        );
        let stretch = port.width / width;
        let moving_axial = if along >= 0.0 {
            Isometry2 {
                origin: [0.0, 0.0],
                x_axis: [0.0, 0.0],
                y_axis: [0.0, stretch],
            }
        } else {
            Isometry2 {
                origin: [0.0, port.width],
                x_axis: [0.0, 0.0],
                y_axis: [0.0, -stretch],
            }
        };
        let fixed_patch = chart(&state, join.edge.panel)?.clone();
        super::bends::add_roll_join(
            ctx,
            &mut state,
            join.metrics.as_ref(),
            port,
            &fixed_patch,
            &join.edge.edge,
            rolled,
            moving_axial,
        )?;
        let body = joined_body(ctx, &state, &rules, domain, shape)?;
        finish(&mut output, state, &rules, body)?;
        return Ok(output);
    }
    let state = SheetState {
        schema: 2,
        algorithm: ALGORITHM_VERSION,
        body: BodyUid::new(uid, 0),
        owner,
        shape_generation: String::new(),
        rules: d.rules,
        rules_version,
        panels: Vec::new(),
        charts: vec![rolled],
        bends: Vec::new(),
        joins: Vec::new(),
        opened: Vec::new(),
        opened_panels: Vec::new(),
        lineage: Vec::new(),
        overlays: Vec::new(),
        gaps: Vec::new(),
        invalidated: None,
        blockers: Vec::new(),
        approximation: None,
    };
    finish(&mut output, state, &rules, shape)?;
    Ok(output)
}

/// How far (mm) a joined roll's profile may lie from the sheet's edge
/// where the join needs it: rounding of the values it was drawn with (as
/// Bend Edges', mitcad#3128).
const NEAR: f64 = 1e-6;

/// A roll that leaves the sheet's edge turned less than this (radians)
/// runs on tangent from its face: no bend.
const ON_TANGENT: f64 = 1e-9;

/// The roll's material across its start may differ this much (a unit
/// vector's) from the sheet's continued.
const SAME_SIDE: f64 = 1e-6;

/// The sheet a contour roll joins (mitcad#3216): of the roll's rules.
fn joined_sheet<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: BodyUid,
    rules: FeatureUid,
    roll_rules: &SheetRulesDef<f64>,
) -> Result<SheetState, String> {
    let (state, sheet_rules) = read(ctx, body)?;
    if state.rules != rules {
        if (sheet_rules.thickness - roll_rules.thickness).abs() > TOLERANCE {
            return Err(
                "the sheet the contour roll joins is of another thickness than the roll's rules: \
                 a joined roll takes the rules of the sheet it joins"
                    .into(),
            );
        }
        return Err(
            "the contour roll's rules are not those of the sheet it joins: a joined roll takes \
             the rules of that sheet"
                .into(),
        );
    }
    Ok(state)
}

/// A free straight edge of a flat face of a sheet that a joined roll's
/// profile runs along (mitcad#3216).
pub(super) struct RollEdge {
    pub(super) panel: PanelId,
    pub(super) edge: MaterialEdge,
    pub(super) port: PortFrame,
}

/// Whether a boundary edge of a domain is joined to another domain already.
fn joined_edge(state: &SheetState, domain: SheetDomainRef, edge: &MaterialEdge) -> bool {
    state.joins.iter().any(|p| {
        [&p.first, &p.second]
            .iter()
            .any(|s| s.boundary.domain == domain && s.boundary.piece == edge.piece)
    })
}

/// The free straight edges of the flat faces of `state` (`t` thick) whose
/// end face holds the line from `a` to `b` (in the model) along all of the
/// edge: both its ends on the end face at one depth, at the edge's two
/// ends. With whether the line runs along part of such an edge only.
fn edges_along(state: &SheetState, t: f64, a: [f64; 3], b: [f64; 3]) -> (Vec<RollEdge>, bool) {
    let mut found = Vec::new();
    let mut partly = false;
    for patch in &state.charts {
        let SheetDomainRef::Panel(panel) = patch.domain else {
            continue;
        };
        if plane(patch).is_err() {
            continue;
        }
        for edge in patch
            .regions
            .iter()
            .flat_map(|r| &r.loops)
            .flat_map(|l| &l.edges)
        {
            let Ok((p, q)) = line(edge) else {
                continue;
            };
            if joined_edge(state, patch.domain, edge) {
                continue;
            }
            let reference = BoundaryRef {
                panel,
                curve: edge.piece.curve.clone(),
                piece: Some(edge.piece.piece),
                range: None,
                at: None,
            };
            let Ok(port) = port_frame_between(state, &reference, p, q) else {
                continue;
            };
            let at = |x: [f64; 3]| {
                let d = sub(x, port.origin);
                [dot(d, port.m), dot(d, port.n), dot(d, port.e)]
            };
            let (pa, pb) = (at(a), at(b));
            let on_face = |c: [f64; 3]| c[0].abs() <= NEAR && c[1] >= -NEAR && c[1] <= t + NEAR;
            if !on_face(pa) || !on_face(pb) || (pa[1] - pb[1]).abs() > NEAR {
                continue;
            }
            let (lo, hi) = (pa[2].min(pb[2]), pa[2].max(pb[2]));
            if lo.abs() <= NEAR && (hi - port.width).abs() <= NEAR {
                found.push(RollEdge {
                    panel,
                    edge: edge.clone(),
                    port,
                });
            } else if hi.min(port.width) - lo.max(0.0) > NEAR {
                partly = true;
            }
        }
    }
    (found, partly)
}

/// The one edge of the sheet a joined roll's profile line (from `a` to `b`
/// in the model) runs along, or why there is none.
fn edge_of(state: &SheetState, t: f64, a: [f64; 3], b: [f64; 3]) -> Result<RollEdge, String> {
    let (mut found, partly) = edges_along(state, t, a, b);
    match found.len() {
        1 => Ok(found.pop().expect("one edge")),
        0 if partly => Err(
            "the profile runs along part of the sheet's edge only: a joined roll's profile runs \
             from one end of the edge to the other"
                .into(),
        ),
        0 => Err(
            "the profile does not lie along a free straight edge of the sheet: a joined roll's \
             profile is one line along an edge of a flat face, on the edge's end face"
                .into(),
        ),
        _ => Err("the profile lies along several edges of the sheet; a roll joins one".into()),
    }
}

/// Where a joined roll goes (mitcad#3216): its edge, the bend from it (none
/// where the roll runs on tangent from the face), and how far the roll
/// moves from where it is drawn so that its start is the bend's far
/// tangent line (or the edge itself).
struct Placed {
    edge: RollEdge,
    metrics: Option<BendMetrics>,
    shift: [f64; 3],
}

/// The join of a roll whose start leaves along `leaves` (a unit vector at
/// right angles to the edge), its front and back at the start of its
/// profile `front` and `back` (in the model, where it is drawn), to
/// `edge`: the bend from the edge turns the face's outward direction to
/// `leaves` (towards its back where positive), of the inside radius
/// `radius` (none: the rules'); the roll's material must continue the
/// face's through it.
fn placed(
    edge: RollEdge,
    rules: &SheetRulesDef<f64>,
    radius: Option<f64>,
    leaves: [f64; 3],
    front: [f64; 3],
    back: [f64; 3],
) -> Result<Placed, String> {
    let port = &edge.port;
    let angle = dot(leaves, port.n).atan2(dot(leaves, port.m));
    let (s, c) = angle.sin_cos();
    // The face's front-to-back direction carried through the bend.
    let continued = add(scale(port.m, -s), scale(port.n, c));
    let across = scale(sub(back, front), 1.0 / rules.thickness);
    if norm(sub(across, continued)) > SAME_SIDE {
        return Err(
            "the roll does not carry on the sheet's material from its edge: its material lies on \
             the other side of the profile; flip the roll's side, or reverse it"
                .into(),
        );
    }
    let (metrics, target) = if angle.abs() <= ON_TANGENT {
        (None, port.origin)
    } else {
        let metrics = BendMetrics::new(angle, radius, rules)?;
        let SheetEmbedding::Plane { front_frame, .. } =
            construction(port, 0.0, 0.0, &metrics).moving
        else {
            return Err("the bend to the roll could not be made".into());
        };
        (Some(metrics), front_frame.origin)
    };
    // Across the edge only: along it the profile lies where the edge does.
    let d = sub(target, front);
    let shift = sub(d, scale(port.e, dot(d, port.e)));
    Ok(Placed {
        edge,
        metrics,
        shift,
    })
}

/// The body of a sheet a roll joins (mitcad#3216): the sheet with the bend
/// to the roll (all of `state` but the roll's chart `roll`, which the sheet
/// construction does not build) joined with the roll's revolved body
/// `rolled`. One solid, the two touching at the roll's start only.
fn joined_body<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    state: &SheetState,
    rules: &SheetRulesDef<f64>,
    roll: SheetDomainRef,
    rolled: K::Shape,
) -> Result<K::Shape, String> {
    let patches: Vec<SheetPatch> = state
        .charts
        .iter()
        .filter(|p| p.domain != roll)
        .cloned()
        .collect();
    let ports: Vec<ShapePort> = state
        .joins
        .iter()
        .filter(|p| p.first.boundary.domain != roll && p.second.boundary.domain != roll)
        .cloned()
        .collect();
    let geometry = ctx
        .kernel
        .sheet_shape(
            &SheetShapeSpec {
                thickness: rules.thickness,
                patches: &patches,
                ports: &ports,
                tolerance: TOLERANCE,
            },
            &ctx.uid.to_string(),
        )
        .map_err(|e| name_walls(ctx, &e.to_string()))?;
    for diagnostic in geometry.diagnostics.clone() {
        ctx.warn(diagnostic);
    }
    let [solid] = geometry.solids.as_slice() else {
        return Err("the sheet with the bend to the roll comes apart in pieces".into());
    };
    let sheet = super::cut::with_overlays(ctx, state, solid.shape.clone())?;
    let volume = |ctx: &EvalContext<'_, K>, shape: &K::Shape| -> Result<f64, String> {
        Ok(ctx
            .kernel
            .mass_properties(shape)
            .map_err(|e| e.to_string())?
            .volume)
    };
    let (v_sheet, v_roll) = (volume(ctx, &sheet)?, volume(ctx, &rolled)?);
    let joined = ctx
        .kernel
        .boolean(crate::kernel::BooleanOp::Join, &[&sheet], &rolled)
        .map_err(|e| {
            format!(
                "the roll could not be joined to the sheet: {}",
                crate::notice::user_message(&e.to_string())
            )
        })?;
    let [piece] = joined.pieces.as_slice() else {
        return Err("the roll does not meet the sheet at its edge".into());
    };
    let v = volume(ctx, &piece.shape)?;
    if (v - v_sheet - v_roll).abs() > 1e-6 * (v_sheet + v_roll).abs().max(1.0) {
        return Err(
            "the roll runs into the sheet it joins: turn it the other way, or make it smaller"
                .into(),
        );
    }
    Ok(piece.shape.clone())
}

/// A sheet a contour roll joins (mitcad#3216) laid flat: after its bends
/// are developed from a flat face ([`super::develop::reconfigure`]), each
/// rolled chart becomes the plane touching the roll where it starts. Its
/// start is straight (the profile one line) and runs on tangent from the
/// bend or face it joins, so the blank lies in their plane.
pub(crate) fn develop_joined(state: &mut SheetState) -> Result<(), String> {
    for patch in &mut state.charts {
        let SheetEmbedding::Rolled(rolled) = &patch.embedding else {
            continue;
        };
        let [origin, x_axis, y_axis, f] = rolled
            .tangent([0.0, 0.0])
            .ok_or("the contour roll has no profile")?;
        let sign = if dot(f, mitcad_vec3::cross(x_axis, y_axis)) > 0.0 {
            MaterialParity::Positive
        } else {
            MaterialParity::Negative
        };
        patch.embedding = SheetEmbedding::Plane {
            front_frame: SketchFrame {
                origin,
                x_axis,
                y_axis,
            },
            front_to_back_sign: sign,
        };
    }
    Ok(())
}

/// The `contour_roll_join` query (mitcad#3216): the sheet body among
/// `sheets` (valid ones, with their thicknesses) whose free straight edge
/// the profile line from `a` to `b` (in the model) runs along as a joined
/// roll's must, if one does.
pub(crate) fn joined_by(
    sheets: &[(BodyUid, &SheetState, f64)],
    a: [f64; 3],
    b: [f64; 3],
) -> Option<BodyUid> {
    sheets.iter().find_map(|(body, state, t)| {
        // Sheets other features do not take are not joined either.
        let usable = rolled_panel(state).is_none() && super::lofted::lofted_panel(state).is_none();
        (usable && edges_along(state, *t, a, b).0.len() == 1).then_some(*body)
    })
}

/// The contour roll's panel of a sheet, if it is one (mitcad#3126).
pub(crate) fn rolled_panel(state: &SheetState) -> Option<PanelId> {
    state
        .charts
        .iter()
        .find_map(|p| match (p.domain, &p.embedding) {
            (SheetDomainRef::Panel(id), SheetEmbedding::Rolled(_)) => Some(id),
            _ => None,
        })
}

#[cfg(test)]
#[path = "roll_tests.rs"]
mod tests;
