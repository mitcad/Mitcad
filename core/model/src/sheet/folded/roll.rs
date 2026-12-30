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
//! - **Cuts** (mitcad#5356). A roll of its own takes Sheet Cut and the
//!   holes and cuts of ordinary features through its thickness at right
//!   angles to it, as a Lofted Flange's sheet does (`lofted_cut.rs`): the
//!   body is the cut's result and the cut's edges on the front are laid
//!   into the blank by the chart's own map ([`flat_side`]: a developed cut
//!   is drawn on the front or the back of a flat region, a line of the
//!   profile at right angles to the axis). On a curved region (mitcad#5373,
//!   [`curved_side`]: the cylinder or cone a line along the axis or slanted
//!   to it turns into) it is drawn on a plane touching the region's front
//!   or back along one of its lines, or on that face, and wrapped onto the
//!   surface through the thickness along its normals. Fillet and Chamfer on
//!   the edges through the thickness are taken the same way.
//!
//! - **Unfold** (mitcad#5719). A roll of its own with no bends is laid flat
//!   whole (`develop::laid_flat`, as its Flat Pattern lays it) and its
//!   Refold gives the rolled body back as it was (`develop::rolled_back`).
//!   With Bends (mitcad#5722) it opens chosen arcs of the section or the
//!   path (about an axis: the turn) and keeps the others rolled
//!   (`roll_open.rs`): the body is the section with those arcs straight,
//!   revolved or swept as the roll's own is ([`rolled_body`]); Refold
//!   rolls them back the same way. The cuts of a cut roll are carried
//!   onto that body cell by cell (mitcad#5728, `roll_cuts.rs`).
//!
//! Other sheet metal features, and every feature on a roll joined to a
//! sheet, do not change the sheet yet: they are refused in words, and the
//! feature is edited.

use std::f64::consts::TAU;

use mitcad_vec3::{add, dot, norm, scale, sub};

use super::bends::{BendMetrics, PortFrame, construction, port_frame_between};
use super::*;
use crate::features::sheet_contour::{ContourSide, rules_of};
use crate::features::sheet_contour_roll::{
    FULL_TURN, RollPath, RollUnroll, SECTION_K, SheetContourRollDef,
};
use crate::kernel::{Axis, Curve3, RevolveSpec};
use crate::profile::{ProfileLoop, ProfileRegion, ProfileSegment};
use crate::sketch::geometry::Curve2;
use crate::sweeps::{PathCurve, PathFrame, SweepOrientation, SweepSpec};
use crate::topo::{RegionKey, SegmentKey};

type P2 = [f64; 2];

/// The chart's first curve (`g50`).
const CHART_CURVES: u32 = 50;

/// Ends of curves this near are joined; a turn this small between pieces is
/// none (they run on tangent).
const JOINED: f64 = 1e-6;
pub(super) const TANGENT: f64 = 1e-6;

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
pub(super) enum Piece {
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

    pub(super) fn start(&self) -> P2 {
        match *self {
            Piece::Line { a, .. } => a,
            Piece::Arc { c, rho, start, .. } => Self::on_arc(c, rho, start),
        }
    }

    pub(super) fn end(&self) -> P2 {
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
    pub(super) fn direction(&self, f: f64) -> P2 {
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

    pub(super) fn reversed(&self) -> Piece {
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
    pub(super) fn offset(&self, d: f64, to_left: bool) -> Option<Piece> {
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

    /// The piece mirrored across the second coordinate's line (its first
    /// coordinate negated; an arc then turns the other way).
    fn mirrored(&self) -> Piece {
        match *self {
            Piece::Line { a, b } => Piece::Line {
                a: [-a[0], a[1]],
                b: [-b[0], b[1]],
            },
            Piece::Arc {
                c,
                rho,
                start,
                sweep,
            } => Piece::Arc {
                c: [-c[0], c[1]],
                rho,
                start: std::f64::consts::PI - start,
                sweep: -sweep,
            },
        }
    }

    /// The piece moved by `dr` along its first coordinate.
    fn shifted(&self, dr: f64) -> Piece {
        match *self {
            Piece::Line { a, b } => Piece::Line {
                a: [a[0] + dr, a[1]],
                b: [b[0] + dr, b[1]],
            },
            Piece::Arc {
                c,
                rho,
                start,
                sweep,
            } => Piece::Arc {
                c: [c[0] + dr, c[1]],
                rho,
                start,
                sweep,
            },
        }
    }

    /// The piece moved by `d` (mitcad#6670).
    pub(super) fn moved(&self, d: P2) -> Piece {
        match *self {
            Piece::Line { a, b } => Piece::Line {
                a: add2(a, d),
                b: add2(b, d),
            },
            Piece::Arc {
                c,
                rho,
                start,
                sweep,
            } => Piece::Arc {
                c: add2(c, d),
                rho,
                start,
                sweep,
            },
        }
    }

    /// The greatest first coordinate of the piece (mitcad#5243).
    fn greatest_r(&self) -> f64 {
        -self.mirrored().least_r()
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

/// The words of [`chain`]'s refusals for a profile or (mitcad#5243) a path.
pub(super) struct ChainWords {
    pub(super) not_line_or_arc: &'static str,
    pub(super) gone: &'static str,
    pub(super) no_length: &'static str,
    pub(super) not_joined: &'static str,
}

const PROFILE_WORDS: ChainWords = ChainWords {
    not_line_or_arc: "a curve of the profile is not a line or an arc: a contour roll's profile is \
                      made of lines and arcs joined end to end",
    gone: "a curve of the profile is no longer in its sketch",
    no_length: "a curve of the profile has no length",
    not_joined: "the profile's curves are not joined end to end in the order they are picked",
};

const PATH_WORDS: ChainWords = ChainWords {
    not_line_or_arc: "a curve of the path is not a line or an arc: a contour roll's path is made \
                      of lines and arcs joined end to end",
    gone: "a curve of the path is no longer in its sketch",
    no_length: "a curve of the path has no length",
    not_joined: "the path's curves are not joined end to end in the order they are picked",
};

/// The profile's curves as pieces in sketch coordinates, each turned to run
/// on from the one before it: the first runs away from the second.
pub(super) fn chain(
    solved: &crate::sketch::solve::Solved,
    curves: &[crate::ids::EntityUid],
    words: &ChainWords,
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
            Some(_) => return Err(words.not_line_or_arc.into()),
            None => return Err(words.gone.into()),
        }
    }
    if pieces.iter().any(|p| p.length() <= TOLERANCE) {
        return Err(words.no_length.into());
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
            return Err(words.not_joined.into());
        }
    }
    Ok(pieces)
}

/// Sketch coordinates to the half-plane's `[r, h]`: `r` from the axis
/// towards the profile, `h` along the axis line.
pub(super) struct HalfPlane {
    pub(super) origin: P2,
    pub(super) r: P2,
    pub(super) h: P2,
    /// The map turns the sketch over (left and right swap).
    pub(super) flipped: bool,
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

    pub(super) fn piece(&self, p: &Piece) -> Piece {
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
pub(super) fn with_bends(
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
pub(super) fn inside_radius(rho: f64, sweep: f64, material_left: bool, t: f64) -> f64 {
    if Piece::towards_centre(sweep, material_left) {
        rho - t
    } else {
        rho
    }
}

/// The section turned into the body: the front, its end, the back run
/// backwards, its start.
pub(super) fn section(front: &[Piece], back: &[Piece]) -> Result<ProfileRegion, String> {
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

/// A section's front and back in the section's coordinates, and whether
/// the material lies to the left of the front.
struct Section {
    front: Vec<Piece>,
    back: Vec<Piece>,
    front_left: bool,
}

/// The section of `profile` (in the section's coordinates, its material on
/// the left when `material_left`): a bend of `radius` (none: the rules')
/// at each corner between two lines, the offset by the thickness, the front
/// the rules' reference side.
fn built_section(
    profile: &[Piece],
    material_left: bool,
    rules: &SheetRulesDef<f64>,
    radius: Option<f64>,
) -> Result<Section, String> {
    let t = rules.thickness;
    let radius = radius.unwrap_or(rules.bend_radius);
    if !(radius.is_finite() && radius > TOLERANCE) {
        return Err("the bends between the profile's lines need a positive bend radius".into());
    }
    let profile = with_bends(profile, material_left, t, radius)?;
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
    Ok(if rules.reference_side == SheetReferenceSide::Front {
        Section {
            front: profile,
            back: offset,
            front_left: material_left,
        }
    } else {
        Section {
            front: offset,
            back: profile,
            front_left: !material_left,
        }
    })
}

/// The front developed across the blank: its pieces with their chart y,
/// and the blank's width.
pub(super) fn across(front: &[Piece], front_left: bool, t: f64, k: f64) -> (Vec<RolledPiece>, f64) {
    let mut width = 0.0;
    let mut pieces = Vec::with_capacity(front.len());
    for piece in front {
        let w = neutral_moment(piece, front_left, t, k).1;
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
        width += w;
    }
    (pieces, width)
}

/// The least and the greatest first coordinate of the section, its
/// thickness with it (mitcad#5243).
pub(super) fn radial_extent(front: &[Piece], back: &[Piece]) -> (f64, f64) {
    front
        .iter()
        .chain(back)
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p.least_r()), hi.max(p.greatest_r()))
        })
}

/// The ends of a path within this distance (mm) of the profile's plane lie
/// on it; the path's start direction within this (a unit vector's) of the
/// plane's normal is square to it (mitcad#5243).
const ON_PLANE: f64 = 1e-6;
const SQUARE: f64 = 1e-6;

/// A piece of the path (in the path sketch's coordinates) in the model, as
/// the path runs.
fn path_curve(frame: &SketchFrame, piece: &Piece) -> Curve3 {
    match *piece {
        Piece::Line { a, b } => Curve3::Line {
            start: frame.point(a),
            end: frame.point(b),
        },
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
            let arc = Curve3::Conic {
                center: frame.point(c),
                normal: frame.normal(),
                x_axis: frame.x_axis,
                major: rho,
                minor: rho,
                start: from,
                end: to,
                closed: false,
            };
            if sweep >= 0.0 {
                arc
            } else {
                mitcad_model_base::curves::reversed(arc)
            }
        }
    }
}

/// A roll of the section about an arc of the path (mitcad#5243): the
/// arc's turn (positive to the path's left), its radius, and the least and
/// greatest distance of the section from its axis.
struct ArcRoll {
    turn: f64,
    radius: f64,
    inside: f64,
    outside: f64,
}

/// A Contour Roll along a path (mitcad#5243): the section carried along a
/// planar path of lines and arcs, a straight run along each line and a roll
/// about each arc's centre, by the kernel's sweep in the frame of the
/// path's plane; one sheet whose blank has the profile developed across it
/// and the path along it, each arc at its neutral radius.
fn along_path<K: Kernel>(
    d: &SheetContourRollDef<f64>,
    path: &RollPath,
    ctx: &mut EvalContext<'_, K>,
    rules: &SheetRulesDef<f64>,
    rules_version: String,
    k: f64,
) -> Result<FeatureOutput<K::Shape>, String> {
    let t = rules.thickness;
    let sketch = ctx.sketch(d.sketch)?;
    let route_sketch = ctx.sketch(path.sketch)?;
    if sketch.developed.is_some() || route_sketch.developed.is_some() {
        return Err(
            "a sketch of the roll lies on a curved face: a contour roll's profile and path lie \
             in sketch planes"
                .into(),
        );
    }
    let drawn = chain(&sketch.solved, &d.curves, &PROFILE_WORDS)?;
    let mut route = chain(&route_sketch.solved, &path.curves, &PATH_WORDS)?;
    let mut names: Vec<String> = path.curves.iter().map(|c| c.curve_name()).collect();
    let route_frame = route_sketch.frame;
    let normal = route_frame.normal();
    let plane = sketch.frame;
    let off_plane = |p: [f64; 3]| dot(sub(p, plane.origin), plane.normal()).abs();
    let first = route_frame.point(route[0].start());
    let last = route_frame.point(route[route.len() - 1].end());
    // The path runs from its end on the profile's plane.
    if off_plane(first) > ON_PLANE && off_plane(last) <= ON_PLANE {
        route = route.iter().rev().map(Piece::reversed).collect();
        names.reverse();
    }
    let origin = route_frame.point(route[0].start());
    if off_plane(origin) > ON_PLANE {
        return Err(
            "the path does not start on the profile's plane: one end of the path lies in the \
             plane of the profile's sketch"
                .into(),
        );
    }
    for (j, pair) in route.windows(2).enumerate() {
        let turn = dot2(pair[0].direction(1.0), pair[1].direction(0.0))
            .clamp(-1.0, 1.0)
            .acos();
        if turn > TANGENT {
            return Err(format!(
                "the path turns a sharp corner where its curves {} and {} meet: a contour roll's \
                 path runs on tangent from each curve to the next; round the corner with an arc",
                j + 1,
                j + 2
            ));
        }
    }
    let world = |v: P2| -> [f64; 3] {
        std::array::from_fn(|i| v[0] * route_frame.x_axis[i] + v[1] * route_frame.y_axis[i])
    };
    let along = world(route[0].direction(0.0));
    if norm(mitcad_vec3::cross(along, plane.normal())) > SQUARE {
        return Err(
            "the path does not leave the profile's plane square to it: its first curve runs at \
             right angles to the profile's sketch"
                .into(),
        );
    }
    // The section's coordinates [a, b]: a to the path's left, b along the
    // path plane's normal, from the path's start.
    let lateral = mitcad_vec3::cross(normal, along);
    let from_origin = sub(origin, plane.origin);
    let r = [dot(plane.x_axis, lateral), dot(plane.y_axis, lateral)];
    let h = [dot(plane.x_axis, normal), dot(plane.y_axis, normal)];
    let half = HalfPlane {
        origin: [
            dot(from_origin, plane.x_axis),
            dot(from_origin, plane.y_axis),
        ],
        r,
        h,
        flipped: cross2(r, h) < 0.0,
    };
    let profile: Vec<Piece> = drawn.iter().map(|p| half.piece(p)).collect();
    let material_left = (d.side == ContourSide::Left) != half.flipped;
    let Section {
        front,
        back,
        front_left,
    } = built_section(&profile, material_left, rules, d.radius)?;
    let (pieces, width) = across(&front, front_left, t, k);
    if width <= TOLERANCE {
        return Err("the profile has no length".into());
    }
    // Each arc of the path: the section's least and greatest distance from
    // its axis, the section clear of the axis.
    let (least, greatest) = radial_extent(&front, &back);
    let mut arcs = Vec::new();
    let mut straight = 0.0;
    for piece in &route {
        match *piece {
            Piece::Line { .. } => straight += piece.length(),
            Piece::Arc { rho, sweep, .. } => {
                let (inside, outside) = if sweep > 0.0 {
                    (rho - greatest, rho - least)
                } else {
                    (rho + least, rho + greatest)
                };
                if inside <= TOLERANCE {
                    return Err(
                        "the section reaches the center of an arc of the path: the arc's radius \
                         must be more than the section's width on the arc's inside"
                            .into(),
                    );
                }
                arcs.push(ArcRoll {
                    turn: sweep,
                    radius: rho,
                    inside,
                    outside,
                });
            }
        }
    }
    // Each arc's neutral radius by the unroll method, one K for all.
    let neutral: Vec<f64> = match d.unroll {
        RollUnroll::KFactor => arcs
            .iter()
            .map(|arc| {
                // The front about the arc's axis: r = R - a to the left, R + a
                // to the right.
                let (about, left) = if arc.turn > 0.0 {
                    (
                        front
                            .iter()
                            .map(|p| p.mirrored().shifted(arc.radius))
                            .collect::<Vec<_>>(),
                        !front_left,
                    )
                } else {
                    (
                        front.iter().map(|p| p.shifted(arc.radius)).collect(),
                        front_left,
                    )
                };
                let moment: f64 = about.iter().map(|p| neutral_moment(p, left, t, k).0).sum();
                moment / width
            })
            .collect(),
        RollUnroll::SectionKFactor => {
            let k = d.section_k_factor.unwrap_or(SECTION_K);
            arcs.iter()
                .map(|arc| arc.inside + k * (arc.outside - arc.inside))
                .collect()
        }
        RollUnroll::DevelopedLength => {
            let length = d
                .developed_length
                .ok_or("the Developed Length unroll method needs the developed length")?;
            if arcs.is_empty() {
                return Err(
                    "the path has no arc: a developed length is laid along the path's arcs, and \
                     its lines keep their lengths"
                        .into(),
                );
            }
            // The one K across the section that gives the length.
            let inside: f64 = arcs.iter().map(|a| a.turn.abs() * a.inside).sum();
            let depth: f64 = arcs
                .iter()
                .map(|a| a.turn.abs() * (a.outside - a.inside))
                .sum();
            let k = (length - straight - inside) / depth;
            arcs.iter()
                .map(|arc| arc.inside + k * (arc.outside - arc.inside))
                .collect()
        }
        RollUnroll::NeutralRadius => {
            return Err(
                "the Neutral Radius unroll method is for a roll about one axis: each arc of a \
                 path has its own radius"
                    .into(),
            );
        }
    };
    if neutral.iter().any(|r| !(r.is_finite() && *r > TOLERANCE)) {
        return Err(
            "the developed length is too short for the path: its arcs would be laid flat at no \
             radius"
                .into(),
        );
    }
    // Along the blank: the runs of the path.
    let mut runs = Vec::with_capacity(route.len());
    let mut x = 0.0;
    let mut rolls = arcs.iter().zip(&neutral);
    for (piece, name) in route.iter().zip(&names) {
        let run = match *piece {
            Piece::Line { .. } => RolledRun {
                from: x,
                to: x + piece.length(),
                turn: 0.0,
                radius: 0.0,
                neutral_radius: 0.0,
                inside: 0.0,
                outside: 0.0,
                curve: name.clone(),
            },
            Piece::Arc { .. } => {
                let (arc, radius) = rolls.next().ok_or("the path's arcs were miscounted")?;
                RolledRun {
                    from: x,
                    to: x + arc.turn.abs() * radius,
                    turn: arc.turn,
                    radius: arc.radius,
                    neutral_radius: *radius,
                    inside: arc.inside,
                    outside: arc.outside,
                    curve: name.clone(),
                }
            }
        };
        x = run.to;
        runs.push(run);
    }
    let length = x;
    // The body: the section swept along the path, its frame turning about
    // the path plane's normal only.
    let region = section(&front, &back)?;
    let curves: Vec<PathCurve> = route
        .iter()
        .zip(&names)
        .map(|(piece, name)| PathCurve {
            name: name.clone(),
            curve: path_curve(&route_frame, piece),
        })
        .collect();
    let shape = ctx
        .kernel
        .sweep(&SweepSpec {
            feature: ctx.uid,
            frame: SketchFrame {
                origin,
                x_axis: lateral,
                y_axis: normal,
            },
            regions: std::slice::from_ref(&region),
            path: &curves,
            extent1: 1.0,
            extent2: 0.0,
            orientation: SweepOrientation::Perpendicular,
            twist: 0.0,
            taper: 0.0,
            guide: None,
            binormal: None,
            end_scale: 1.0,
            path_frame: Some(PathFrame::ConstantBinormal(normal)),
            tips: [None, None],
            older_start: false,
        })
        .map_err(|e| {
            format!(
                "the contour roll's body could not be built: {}",
                crate::notice::user_message(&e.to_string())
            )
        })?;
    let radii = neutral
        .iter()
        .map(|r| format!("{r:.3} mm"))
        .collect::<Vec<_>>()
        .join(", ");
    ctx.inform(if neutral.is_empty() {
        format!("the blank is {length:.3} mm long and {width:.3} mm wide")
    } else {
        format!(
            "the blank is {length:.3} mm long and {width:.3} mm wide: the path's arcs rolled at \
             neutral radii of {radii}"
        )
    });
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
    let rolled = SheetPatch {
        domain: SheetDomainRef::Panel(PanelId {
            feature: uid,
            slot: 0,
        }),
        regions: vec![blank],
        embedding: SheetEmbedding::Rolled(RolledEmbedding {
            centre: origin,
            axis: normal,
            radial_start: lateral,
            angular_direction: along,
            angle_extent: arcs.iter().map(|a| a.turn.abs()).sum(),
            neutral_radius: 0.0,
            pieces,
            material_left: front_left,
            k_factor: k,
            path: runs,
            opened: Vec::new(),
        }),
    };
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
        cut_walls: Vec::new(),
        copiers: Vec::new(),
        blockers: Vec::new(),
        approximation: None,
    };
    let mut output = FeatureOutput::default();
    finish(&mut output, state, rules, shape)?;
    Ok(output)
}

pub(crate) fn contour_roll<K: Kernel>(
    d: &SheetContourRollDef<f64>,
    ctx: &mut EvalContext<'_, K>,
) -> Result<FeatureOutput<K::Shape>, String> {
    let (rules, rules_version) = rules_of(ctx, d.rules)?;
    let t = rules.thickness;
    let k = super::curved::rolled_k(&rules)?;
    // Along a path (mitcad#5243).
    if let Some(path) = &d.path {
        return along_path(d, path, ctx, &rules, rules_version, k);
    }
    let (Some(axis_line), Some(angle)) = (d.axis, d.angle) else {
        return Err(
            "a contour roll needs an axis line to turn about, or a path to run along".into(),
        );
    };
    // The sheet the roll joins (mitcad#3216), of the same rules.
    let base = d
        .body
        .map(|body| joined_sheet(ctx, body, d.rules, &rules))
        .transpose()?;
    if base.is_some() && angle >= FULL_TURN {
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
    let (a0, a1) = match crate::features::sketch::curve_of(&sketch.solved, axis_line) {
        Some(Curve2::Line { a, b }) => (*a, *b),
        Some(_) => {
            return Err("the axis is not a line: a contour roll turns about a sketch line".into());
        }
        None => return Err("the axis is no longer in the profile's sketch".into()),
    };
    let h = unit2(sub2(a1, a0)).ok_or("the axis line has no length")?;
    let drawn = chain(&sketch.solved, &d.curves, &PROFILE_WORDS)?;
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
    let Section {
        front,
        back,
        front_left,
    } = built_section(&profile, material_left, &rules, d.radius)?;
    if front.iter().chain(&back).any(|p| p.least_r() <= TOLERANCE) {
        return Err(
            "the sheet would reach the axis: a contour roll's profile and its thickness lie on \
             one side of the axis"
                .into(),
        );
    }
    // Across the blank: the profile developed.
    let (pieces, width) = across(&front, front_left, t, k);
    if width <= TOLERANCE {
        return Err("the profile has no length".into());
    }
    let moment: f64 = front
        .iter()
        .map(|p| neutral_moment(p, front_left, t, k).0)
        .sum();
    // Along the blank: the rolled angle at the unroll method's radius.
    let full = angle >= FULL_TURN;
    let gap = if full { d.gap.unwrap_or(t) } else { 0.0 };
    let neutral_radius = match d.unroll {
        RollUnroll::KFactor => moment / width,
        // Across the section from the axis (mitcad#5243).
        RollUnroll::SectionKFactor => {
            let (inside, outside) = radial_extent(&front, &back);
            inside + d.section_k_factor.unwrap_or(SECTION_K) * (outside - inside)
        }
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
                length / angle
            }
        }
    };
    if !(neutral_radius.is_finite() && neutral_radius > TOLERANCE) {
        return Err("the roll's neutral radius must be positive".into());
    }
    let turned = if full {
        TAU - gap / neutral_radius
    } else {
        angle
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
            path: Vec::new(),
            opened: Vec::new(),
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
        cut_walls: Vec::new(),
        copiers: Vec::new(),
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
pub(super) fn joined_edge(state: &SheetState, domain: SheetDomainRef, edge: &MaterialEdge) -> bool {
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

/// Whether a body's sheet is a Contour Roll's (mitcad#5356: Sheet Cut
/// takes it on its own, as it takes a Lofted Flange's).
pub(crate) fn is_rolled<K: Kernel>(ctx: &mut EvalContext<'_, K>, body: BodyUid) -> bool {
    ctx.require_sheet(body)
        .is_ok_and(|state| rolled_panel(&state).is_some())
}

/// The material direction of the flat region of a roll whose front (along
/// it) or back (against it) holds a sketch's plane (mitcad#5356): a line of
/// the profile at right angles to the axis (along a path, to the path's
/// plane) turns, or runs, in one plane; None where no flat region's front
/// or back holds it.
pub(crate) fn flat_side(r: &RolledEmbedding, frame: &SketchFrame, t: f64) -> Option<[f64; 3]> {
    flat_region(r, frame, t).map(|(_, direction)| direction)
}

/// [`flat_side`] with the index of the flat region's piece of the profile
/// (mitcad#5792: a cut carried across the roll's arcs starts from it).
pub(crate) fn flat_region(
    r: &RolledEmbedding,
    frame: &SketchFrame,
    t: f64,
) -> Option<(usize, [f64; 3])> {
    // The roll as it lies, its opened arcs straight (mitcad#5722).
    let laid = r.laid();
    let r: &RolledEmbedding = &laid;
    let n = frame.normal();
    if dot(n, r.axis).abs() < 1.0 - 1e-9 {
        return None;
    }
    for (index, piece) in r.pieces.iter().enumerate() {
        if piece.centre.is_some() || (piece.end[1] - piece.start[1]).abs() > 1e-9 {
            continue;
        }
        // Towards the back along the axis: +1 or -1.
        let back = r.back_normal(0.5 * (piece.from + piece.to))?[1];
        let front = add(r.centre, scale(r.axis, piece.start[1]));
        let offset = dot(sub(frame.origin, front), r.axis);
        if offset.abs() <= 1e-6 {
            return Some((index, scale(r.axis, back)));
        }
        if (offset - t * back).abs() <= 1e-6 {
            return Some((index, scale(r.axis, -back)));
        }
    }
    None
}

/// The front of a roll's section as its pieces lie (mitcad#5722), in the
/// section's coordinates.
fn front_of(r: &RolledEmbedding) -> Vec<Piece> {
    r.pieces
        .iter()
        .map(|p| match p.centre {
            None => Piece::Line {
                a: p.start,
                b: p.end,
            },
            Some(c) => {
                let v = sub2(p.start, c);
                Piece::Arc {
                    c,
                    rho: len2(v),
                    start: v[1].atan2(v[0]),
                    sweep: p.sweep,
                }
            }
        })
        .collect()
}

/// The section of a roll's chart as it lies (mitcad#5722): its front and
/// its back, the front moved the thickness `t` towards the material, in
/// the section's coordinates.
fn laid_section(r: &RolledEmbedding, t: f64) -> Result<(Vec<Piece>, Vec<Piece>), String> {
    let laid = r.laid();
    let front = front_of(&laid);
    let back = front
        .iter()
        .map(|p| p.offset(t, laid.material_left))
        .collect::<Option<Vec<_>>>()
        .ok_or("an arc of the contour roll's section is tighter than the sheet's thickness")?;
    Ok((front, back))
}

/// The body of a Contour Roll of its own as its chart `r` lies, `t` thick
/// (mitcad#5722): the section with its opened arcs straight, turned about
/// the axis as the roll's feature turns it, or carried along the path's
/// runs (its opened arcs straight runs) as the feature sweeps it; about an
/// axis with the turn opened, the section run straight along the
/// direction the roll turned towards. Named after the roll (`feature`), as
/// its own body is: each face of the section's curves keeps its name.
/// With no arc opened, the roll's own body again.
pub(crate) fn rolled_body<K: Kernel>(
    kernel: &K,
    feature: FeatureUid,
    r: &RolledEmbedding,
    t: f64,
) -> Result<K::Shape, String> {
    let laid = r.laid();
    let (front, back) = laid_section(r, t)?;
    swept_section(
        kernel,
        feature,
        r.path.is_empty(),
        &laid,
        &front,
        &back,
        None,
    )
}

/// The material of one cell of a Contour Roll's blank as its chart `r`
/// lies (mitcad#5728): the section's piece `piece` between the depths
/// `depths` behind the front (beyond the front and the back where they
/// pass them), along the path's run `run` (about an axis, the whole
/// turn), built as [`rolled_body`] builds the roll and named after
/// `feature`.
pub(crate) fn cell_body<K: Kernel>(
    kernel: &K,
    feature: FeatureUid,
    r: &RolledEmbedding,
    run: Option<usize>,
    piece: usize,
    depths: [f64; 2],
) -> Result<K::Shape, String> {
    let laid = r.laid();
    let front = front_of(&laid);
    let p = front
        .get(piece)
        .ok_or("the contour roll's section has no such piece")?;
    let at = |d: f64| {
        p.offset(d, laid.material_left)
            .ok_or("an arc of the contour roll's section is tighter than the sheet's thickness")
    };
    let (near, far) = (at(depths[0])?, at(depths[1])?);
    swept_section(
        kernel,
        feature,
        r.path.is_empty(),
        &laid,
        &[near],
        &[far],
        run,
    )
}

/// The section between `front` and `back` (in the section's coordinates)
/// turned or swept as the roll `laid` lies (`about_axis`: a roll about an
/// axis, its turn opened where `laid` has a path): all its runs, or only
/// the run `only` along a path.
fn swept_section<K: Kernel>(
    kernel: &K,
    feature: FeatureUid,
    about_axis: bool,
    laid: &RolledEmbedding,
    front: &[Piece],
    back: &[Piece],
    only: Option<usize>,
) -> Result<K::Shape, String> {
    let region = section(front, back)?;
    let frames = laid.run_frames();
    let start = match only {
        Some(i) if !about_axis => frames
            .get(i)
            .copied()
            .ok_or("the contour roll's path has no such run")?,
        _ => RunFrame {
            origin: laid.centre,
            lateral: laid.radial_start,
            along: laid.angular_direction,
        },
    };
    let frame = SketchFrame {
        origin: start.origin,
        x_axis: start.lateral,
        y_axis: laid.axis,
    };
    let unmade = |e: crate::kernel::KernelError| {
        format!(
            "the contour roll's body could not be built: {}",
            crate::notice::user_message(&e.to_string())
        )
    };
    // About an axis.
    if about_axis {
        if laid.path.is_empty() {
            if front.iter().chain(back).any(|p| p.least_r() <= TOLERANCE) {
                return Err(
                    "the opened arcs would carry the sheet across the roll's axis: open fewer of \
                     the section's arcs, or open the roll's turn with them"
                        .into(),
                );
            }
            return kernel
                .revolve(&RevolveSpec {
                    feature,
                    frame,
                    regions: std::slice::from_ref(&region),
                    axis: Axis {
                        origin: laid.centre,
                        direction: mitcad_vec3::cross(laid.radial_start, laid.angular_direction),
                    },
                    angle1: laid.angle_extent,
                    angle2: None,
                    target: None,
                })
                .map_err(unmade);
        }
        // The turn opened: straight along where the roll turned towards.
        return kernel
            .extrude(&crate::kernel::ExtrudeSpec {
                feature,
                frame,
                regions: std::slice::from_ref(&region),
                direction: laid.angular_direction,
                start: 0.0,
                end: laid.length(),
            })
            .map_err(unmade);
    }
    // Along the path: each run from where the one before it ends.
    let (least, greatest) = radial_extent(front, back);
    let mut curves = Vec::with_capacity(laid.path.len());
    for (i, (run, at)) in laid.path.iter().zip(&frames).enumerate() {
        if only.is_some_and(|k| k != i) {
            continue;
        }
        let curve = if run.turn == 0.0 || run.neutral_radius <= 0.0 {
            Curve3::Line {
                start: at.origin,
                end: add(at.origin, scale(at.along, run.to - run.from)),
            }
        } else {
            let s = run.turn.signum();
            let inside = if s > 0.0 {
                run.radius - greatest
            } else {
                run.radius + least
            };
            if inside <= TOLERANCE {
                return Err(
                    "the opened arcs would carry the section across the center of an arc of the \
                     path: open that arc of the path with them, or fewer of the section's arcs"
                        .into(),
                );
            }
            // From the run's start about its centre, the way the path turns.
            Curve3::Conic {
                center: add(at.origin, scale(at.lateral, s * run.radius)),
                normal: scale(laid.axis, s),
                x_axis: scale(at.lateral, -s),
                major: run.radius,
                minor: run.radius,
                start: 0.0,
                end: run.turn.abs(),
                closed: false,
            }
        };
        let name = if run.curve.is_empty() {
            format!("c{}", i + 1)
        } else {
            run.curve.clone()
        };
        curves.push(PathCurve { name, curve });
    }
    kernel
        .sweep(&SweepSpec {
            feature,
            frame,
            regions: std::slice::from_ref(&region),
            path: &curves,
            extent1: 1.0,
            extent2: 0.0,
            orientation: SweepOrientation::Perpendicular,
            twist: 0.0,
            taper: 0.0,
            guide: None,
            binormal: None,
            end_scale: 1.0,
            path_frame: Some(PathFrame::ConstantBinormal(laid.axis)),
            tips: [None, None],
            older_start: false,
        })
        .map_err(unmade)
}

/// A curved region of a roll that a developed cut is drawn on (mitcad#5373):
/// the cylinder or the cone that a line of the profile along the axis or
/// slanted to it turns into, its front or its back, as the development the
/// cut's profiles wrap onto, and that line in the section.
#[derive(Debug, Clone)]
pub(crate) struct CurvedSide {
    /// The surface the sketch lies on, its `internal` as the roll's
    /// material lies: sunk into it, the profiles go towards the other
    /// surface.
    pub development: crate::developed::Development,
    /// The line of the profile on that surface, in the section `[r, h]`.
    line: [P2; 2],
    /// The index of that line among the profile's pieces (mitcad#5792: a
    /// cut carried across the roll's arcs starts from it).
    pub(crate) piece: usize,
    centre: [f64; 3],
    axis: [f64; 3],
}

/// How far (mm) a cut's profile may reach past the ends of the curved
/// region it is drawn on: rounding of the values it was drawn with.
const IN_REGION: f64 = 1e-6;

impl CurvedSide {
    /// Whether the regions wrapped onto the surface lie within the curved
    /// region: every sampled point between the line's ends across the roll.
    pub(crate) fn holds(&self, regions: &[ProfileRegion]) -> bool {
        let d = sub2(self.line[1], self.line[0]);
        let Some(u) = unit2(d) else {
            return false;
        };
        let length = len2(d);
        regions
            .iter()
            .flat_map(|r| r.polygons())
            .flatten()
            .all(|p| {
                let w = sub(self.development.point(p), self.centre);
                let h = dot(w, self.axis);
                let q = [norm(sub(w, scale(self.axis, h))), h];
                let along = dot2(sub2(q, self.line[0]), u);
                (-IN_REGION..=length + IN_REGION).contains(&along)
            })
    }
}

/// The surface a line of the section `[r, h]` turns into: a cylinder of a
/// radius, or a cone of its apex (`h` on the axis), the direction along
/// the axis its radius grows in (+1 or -1) and its half angle.
#[derive(Debug, Clone, Copy)]
enum Turned {
    Cylinder(f64),
    Cone { apex: f64, grows: f64, half: f64 },
}

fn turned(line: [P2; 2]) -> Turned {
    let [a, b] = line;
    let (dr, dh) = (b[0] - a[0], b[1] - a[1]);
    if dr.abs() <= JOINED {
        return Turned::Cylinder(0.5 * (a[0] + b[0]));
    }
    Turned::Cone {
        apex: a[1] - a[0] * dh / dr,
        grows: if dr * dh > 0.0 { 1.0 } else { -1.0 },
        half: (dr.abs() / dh.abs()).atan(),
    }
}

/// The material direction of a curved region of a roll whose front or
/// back the sketch lies on (mitcad#5373): a plane touching that cylinder
/// or cone along one of its lines, within the roll's turn, or the face
/// itself (a sketch on a curved face, `developed`). None where no curved
/// region's front or back holds the sketch, and for a roll along a path.
pub(crate) fn curved_side(
    r: &RolledEmbedding,
    frame: &SketchFrame,
    developed: Option<&crate::developed::Development>,
    t: f64,
) -> Option<CurvedSide> {
    if !r.path.is_empty() {
        return None;
    }
    for (index, piece) in r.pieces.iter().enumerate() {
        // Arcs turn into tori, lines at right angles to the axis into flat
        // regions.
        if piece.centre.is_some() || (piece.end[1] - piece.start[1]).abs() <= JOINED {
            continue;
        }
        // Towards the back, in the section.
        let n = r.back_normal(0.5 * (piece.from + piece.to))?;
        for back in [false, true] {
            let shift = if back { t } else { 0.0 };
            let line = [
                add2(piece.start, scale2(n, shift)),
                add2(piece.end, scale2(n, shift)),
            ];
            let found = match developed {
                Some(d) => on_face(r, d, line),
                None => on_touching_plane(r, frame, line, n),
            };
            let Some(mut development) = found else {
                continue;
            };
            // Towards the other surface: inside the surface's outward
            // normal (away from the axis, a cone's tilted to its apex) or
            // not.
            let m = if back { scale2(n, -1.0) } else { n };
            let away = match turned(line) {
                Turned::Cylinder(_) => m[0],
                Turned::Cone { grows, half, .. } => m[0] * half.cos() - m[1] * grows * half.sin(),
            };
            development.internal = away > 0.0;
            return Some(CurvedSide {
                development,
                line,
                piece: index,
                centre: r.centre,
                axis: r.axis,
            });
        }
    }
    None
}

/// The development of a sketch on a plane touching the surface `line`
/// turns into along one of its lines (`n` the surface's normal in the
/// section), within the roll's turn; None for any other plane.
fn on_touching_plane(
    r: &RolledEmbedding,
    frame: &SketchFrame,
    line: [P2; 2],
    n: P2,
) -> Option<crate::developed::Development> {
    use crate::developed::{DevelopedSurface, Development};
    if n[0].abs() <= TANGENT {
        return None;
    }
    let normal = frame.normal();
    let along = dot(normal, r.axis);
    let across = sub(normal, scale(r.axis, along));
    for sign in [1.0, -1.0] {
        // The sketch's normal is the surface's (or against it) at the
        // angle phi: its part across the axis that angle's radial
        // direction, its part along the axis the normal's own.
        if (along - sign * n[1]).abs() > TANGENT || (norm(across) - n[0].abs()).abs() > TANGENT {
            continue;
        }
        let radial = scale(across, sign / n[0]);
        let mut phi = dot(radial, r.angular_direction)
            .atan2(dot(radial, r.radial_start))
            .rem_euclid(TAU);
        if TAU - phi <= TANGENT {
            phi = 0.0;
        }
        if phi > r.angle_extent + TANGENT {
            continue;
        }
        let (sin, cos) = phi.sin_cos();
        let radial = add(scale(r.radial_start, cos), scale(r.angular_direction, sin));
        let surface_normal = add(scale(radial, n[0]), scale(r.axis, n[1]));
        let foot = r.placed(line[0], phi);
        if dot(sub(frame.origin, foot), surface_normal).abs() > 1e-6 {
            continue;
        }
        return Some(match turned(line) {
            // The plane is parallel to the axis: the wrap takes its own
            // coordinates.
            Turned::Cylinder(radius) => Development {
                surface: DevelopedSurface::Cylinder { radius },
                origin: r.centre,
                axis: r.axis,
                frame: *frame,
                internal: false,
            },
            // A cone's wrap lays its development against it along a line
            // in a plane parallel to the axis (`EmbossWrapSpec`): the
            // touching plane turned about the line it touches along into
            // that plane, its coordinates across the line and along it
            // kept (its origin at the height of the sketch's).
            Turned::Cone { apex, grows, half } => {
                let axis = scale(r.axis, grows);
                let apex = add(r.centre, scale(r.axis, apex));
                let generator = add(scale(radial, half.sin()), scale(axis, half.cos()));
                let touch = add(
                    apex,
                    scale(generator, dot(sub(frame.origin, apex), generator)),
                );
                let side = mitcad_vec3::cross(axis, radial);
                let laid =
                    |v: [f64; 3]| add(scale(side, dot(v, side)), scale(axis, dot(v, generator)));
                Development {
                    surface: DevelopedSurface::Cone { half_angle: half },
                    origin: apex,
                    axis,
                    frame: SketchFrame {
                        origin: add(touch, scale(side, dot(sub(frame.origin, touch), side))),
                        x_axis: laid(frame.x_axis),
                        y_axis: laid(frame.y_axis),
                    },
                    internal: false,
                }
            }
        });
    }
    None
}

/// The development of a sketch on a curved face, when that face is the
/// surface `line` turns into: a cylinder of its radius about the roll's
/// axis, or a cone of its apex and half angle. None for any other face.
fn on_face(
    r: &RolledEmbedding,
    d: &crate::developed::Development,
    line: [P2; 2],
) -> Option<crate::developed::Development> {
    use crate::developed::DevelopedSurface;
    let parallel = dot(d.axis, r.axis);
    if parallel.abs() < 1.0 - TANGENT {
        return None;
    }
    let w = sub(d.origin, r.centre);
    let h = dot(w, r.axis);
    if norm(sub(w, scale(r.axis, h))) > 1e-6 {
        return None;
    }
    let same = match (&d.surface, turned(line)) {
        (DevelopedSurface::Cylinder { radius }, Turned::Cylinder(own)) => {
            (radius - own).abs() <= 1e-6
        }
        (DevelopedSurface::Cone { half_angle }, Turned::Cone { apex, grows, half }) => {
            (half_angle - half).abs() <= 1e-7 && parallel * grows > 0.0 && (h - apex).abs() <= 1e-6
        }
        _ => false,
    };
    same.then(|| d.clone())
}

#[cfg(test)]
#[path = "roll_tests.rs"]
mod tests;
