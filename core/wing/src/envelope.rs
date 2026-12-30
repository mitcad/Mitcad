// SPDX-License-Identifier: MIT
//! What is left inside the wing under its skin (`docs/wings.md`, "The
//! envelope"): a rib's outline in its plane, and the solid of a conforming
//! rib. The curves themselves are [`crate::cut`]'s.

use mitcad_model_base::segments::NamedSegment;
use mitcad_sketch::airfoil::FIT_TOLERANCE;
use mitcad_sketch::airfoil::spline::reversed;
use mitcad_sketch::geometry::Nurbs;
use mitcad_vec3::vec2::{self, Vec2};
use mitcad_vec3::{Vec3, add_scaled, cross, dot, scale, sub, unit};

use crate::cut::{Closing, Cutter, Hit, SideCurve, Trimmed, surface};
use crate::fit::{CurveFn, fit, line, numbered, segment, stations_between};
use crate::layout::{Plane, Seat};
use crate::spec::{RibShape, Side};
use crate::wing::Wing;

/// Places round a side that a rib's faces are measured at.
const MEASURED: usize = 24;

/// A rib past the wing's end by less than this is not, mm.
const PAST: f64 = 1e-6;

/// A flat rib's outline.
#[derive(Debug, Clone, PartialEq)]
pub struct RibOutline {
    /// The rib's middle plane; the segments are in its coordinates.
    pub plane: Plane,
    /// Closed, counter-clockwise with the normal towards the viewer, end to
    /// end: `lower` (`lower2`, … where a leaning rib goes over a panel
    /// boundary, numbered from the nose), `trailing_edge` or `rear`, `upper`
    /// (…), `front` or `nose`. What the rib does not have is left out.
    pub segments: Vec<NamedSegment>,
    /// How far the extruded rib stands out of the envelope, at most.
    pub edge_excess: f64,
    /// It goes past the root's plane or the last station.
    pub past_end: bool,
}

/// The values of a shape that have to be right before anything is cut.
fn check(shape: &RibShape) -> Result<(), String> {
    let least = |value: f64| value.is_finite() && value >= 0.0;
    if !(least(shape.upper_allowance) && least(shape.lower_allowance)) {
        return Err("a skin allowance must not be negative".to_owned());
    }
    if !least(shape.clearance) {
        return Err("a rib's clearance must not be negative".to_owned());
    }
    if !(least(shape.leading_edge_setback) && least(shape.trailing_edge_setback)) {
        return Err("a rib's setback must not be negative".to_owned());
    }
    let (start, end) = (shape.chord_start_ratio, shape.chord_end_ratio);
    if !(start >= 0.0 && start < end && end <= 1.0) {
        return Err(
            "a rib's part of the chord must start before it ends, between 0 % and 100 %".to_owned(),
        );
    }
    Ok(())
}

/// The splines of one side of an outline, from the nose to the tail: one,
/// or one on each panel of a leaning rib.
fn side_splines(trimmed: &Trimmed<'_>, i: usize, level: bool) -> Result<Vec<Nurbs>, String> {
    let curve = &trimmed.curves[i];
    let [from, to] = trimmed.range[i];
    let mut splines = Vec::new();
    if let Some(spline) = curve.exact(from, to) {
        splines.push(spline);
    } else {
        // A level rib at a boundary may go over between the panels too, by
        // a hair: its curves stay one each.
        let mut ends = vec![from];
        if !level {
            ends.extend(curve.changes(from, to));
        }
        ends.push(to);
        for w in ends.windows(2) {
            let at = |t: f64| curve.at(t);
            let stations = stations_between(&trimmed.knots, w[0], w[1]);
            splines.extend(fit(&[&at], stations, FIT_TOLERANCE * trimmed.chord)?);
        }
    }
    join_ends(&mut splines, trimmed.corners[i]);
    Ok(splines)
}

/// The first and the last point to the last bit those of the corners, and
/// pieces that meet on one point.
fn join_ends(splines: &mut [Nurbs], corners: [Vec2; 2]) {
    let count = splines.len();
    for i in 0..count {
        let start = if i == 0 {
            corners[0]
        } else {
            splines[i - 1].control[splines[i - 1].control.len() - 1]
        };
        splines[i].control[0] = start;
    }
    if let Some(last) = splines.last_mut().and_then(|s| s.control.last_mut()) {
        *last = corners[1];
    }
}

fn closings(pieces: &[Closing]) -> impl Iterator<Item = NamedSegment> + '_ {
    pieces.iter().map(|p| line(p.name, p.from, p.to))
}

/// The outline of the two sides' splines, from the nose to the tail each,
/// and what closes them.
fn outline(sides: &[Vec<Nurbs>; 2], front: &[Closing], rear: &[Closing]) -> Vec<NamedSegment> {
    let [upper, lower] = sides;
    let mut segments: Vec<NamedSegment> = lower
        .iter()
        .enumerate()
        .map(|(i, s)| segment(numbered("lower", i), s))
        .collect();
    segments.extend(closings(rear));
    segments.extend(
        upper
            .iter()
            .enumerate()
            .rev()
            .map(|(i, s)| segment(numbered("upper", i), &reversed(s))),
    );
    segments.extend(closings(front));
    segments
}

/// How deep under a side of the wing's surface `p` lies, and the surface's
/// normal at its foot, outwards; from the place on it at `u` and `z` near
/// the foot. In front of the nose and behind the trailing edge the foot is
/// at the end of the side.
pub(crate) fn depth_under(
    wing: &Wing,
    side: Side,
    mut u: f64,
    mut z: f64,
    p: Vec3,
) -> Option<(f64, Vec3)> {
    let (mut place, mut normal) = surface(wing, wing.panel_at(z), side, u, z)?;
    let mut away = sub(p, place[0]);
    for _ in 0..30 {
        let [_, du, dz] = place;
        let (a, b, c) = (dot(du, du), dot(du, dz), dot(dz, dz));
        let det = a * c - b * b;
        if det <= 0.0 {
            break;
        }
        let (r, s) = (dot(away, du), dot(away, dz));
        let (mut step_u, mut step_z) = ((c * r - b * s) / det, (a * s - b * r) / det);
        if (u <= 0.0 && step_u < 0.0) || (u >= 1.0 && step_u > 0.0) {
            (step_u, step_z) = (0.0, s / c);
        }
        // Where the surface bends more than the point is far, a whole step
        // goes too far: never farther away.
        let mut next = None;
        for halved in 0..12 {
            let part = 0.5f64.powi(halved);
            let (to_u, to_z) = ((u + part * step_u).clamp(0.0, 1.0), z + part * step_z);
            let (there, turned) = surface(wing, wing.panel_at(to_z), side, to_u, to_z)?;
            let left = sub(p, there[0]);
            if dot(left, left) <= dot(away, away) {
                next = Some((to_u, to_z, there, turned, left));
                break;
            }
        }
        let Some((to_u, to_z, there, turned, left)) = next else {
            break;
        };
        let still = (to_u - u).abs() < 1e-10 && (to_z - z).abs() < 1e-7;
        (u, z, place, normal, away) = (to_u, to_z, there, turned, left);
        if still {
            break;
        }
    }
    Some((-dot(away, normal), normal))
}

/// How far a corner is out of the wedge between two surfaces, given how far
/// it is out of each and that one's normal, outwards: the distance from the
/// nearer surface, or from the edge where they meet.
fn out_of_wedge((a, m): (f64, Vec3), (b, n): (f64, Vec3)) -> f64 {
    let c = dot(m, n);
    if a <= 0.0 && b <= 0.0 {
        return 0.0;
    }
    if a > 0.0 && b <= a * c {
        return a;
    }
    if b > 0.0 && a <= b * c {
        return b;
    }
    let square = 1.0 - c * c;
    if square <= 1e-12 {
        return a.max(b);
    }
    ((a * a + b * b - 2.0 * a * b * c) / square).sqrt()
}

/// How far the outline's front and rear corners stand out when they move by
/// half the thickness either way: on the surfaces they are the last places,
/// so that the feet of [`depth_under`] do not see it.
fn corners_out(wing: &Wing, seat: &Seat, trimmed: &Trimmed<'_>, depths: [f64; 2]) -> Option<f64> {
    let half = 0.5 * seat.thickness;
    // A side of the envelope at a place along z: a point near the corner and
    // the normal.
    let skin = |i: usize, foot: &(usize, f64, Hit), by: f64| -> Option<(Vec3, Vec3)> {
        let side = [Side::Upper, Side::Lower][i];
        let ([at, ..], normal) = surface(wing, foot.0, side, foot.1, foot.2.z + by)?;
        Some((add_scaled(at, normal, -depths[i]), normal))
    };
    // The wing's own trailing edge there, a plane as far as a rib is thick.
    let edge = |panel: usize, z: f64| -> Option<(Vec3, Vec3)> {
        let ([a, _, along], _) = surface(wing, panel, Side::Upper, 1.0, z)?;
        let ([b, _, _], _) = surface(wing, panel, Side::Lower, 1.0, z)?;
        let normal = unit(cross(along, sub(a, b)))?;
        let aft = dot(normal, sub(a, wing.chord_point(z, 0.0))) >= 0.0;
        Some((a, if aft { normal } else { scale(normal, -1.0) }))
    };
    // How much farther out of a face a corner is after a step: the face is
    // that at the step's end, as the wing may bend on the way.
    let out = |corner: Vec3,
               step: Vec3,
               face: &dyn Fn(f64) -> Option<(Vec3, Vec3)>|
     -> Option<(f64, Vec3)> {
        let ((from, was), (to, normal)) = (face(0.0)?, face(step[2])?);
        let now = dot(sub(add_scaled(corner, step, 1.0), to), normal);
        Some((now - dot(sub(corner, from), was), normal))
    };
    // Both faces of the rib on the root's plane are the same.
    let faces: &[f64] = if seat.shared { &[1.0] } else { &[1.0, -1.0] };
    let mut most = 0.0f64;
    for (end, pieces) in [&trimmed.front, &trimmed.rear].into_iter().enumerate() {
        // A cut is the rib's own, not the envelope's.
        if pieces.iter().any(|p| p.name == "front" || p.name == "rear") {
            continue;
        }
        let mut feet = [None, None];
        for (foot, (curve, range)) in feet
            .iter_mut()
            .zip(trimmed.curves.iter().zip(trimmed.range))
        {
            *foot = curve.foot(range[end]);
        }
        let feet = [feet[0]?, feet[1]?];
        let closed = pieces.iter().any(|p| p.name == "trailing_edge");
        for (i, corners) in trimmed.corners.iter().enumerate() {
            let corner = seat.plane.point(corners[end]);
            for face in faces {
                let step = scale(seat.normal, face * half);
                let own = out(corner, step, &|by| skin(i, &feet[i], by))?;
                let other = if closed {
                    let (panel, _, hit) = &feet[0];
                    out(corner, step, &|by| edge(*panel, hit.z + by))?
                } else {
                    out(corner, step, &|by| skin(1 - i, &feet[1 - i], by))?
                };
                most = most.max(out_of_wedge(own, other));
            }
        }
    }
    Some(most)
}

/// How far a rib extruded from its middle plane stands out of the envelope,
/// and whether it goes past the wing's ends.
fn faces(wing: &Wing, seat: &Seat, trimmed: &Trimmed<'_>, depths: [f64; 2]) -> (f64, bool) {
    let half = 0.5 * seat.thickness;
    let mut excess = corners_out(wing, seat, trimmed, depths).unwrap_or(0.0);
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    for (i, side) in [Side::Upper, Side::Lower].into_iter().enumerate() {
        let [from, to] = trimmed.range[i];
        for k in 0..=MEASURED {
            let w = from + (to - from) * k as f64 / MEASURED as f64;
            let Some((_, u, hit)) = trimmed.curves[i].foot(w) else {
                continue;
            };
            let middle = seat.plane.point(hit.p);
            for face in [-half, half] {
                let p = add_scaled(middle, seat.normal, face);
                (low, high) = (low.min(p[2]), high.max(p[2]));
                // Both faces of the rib on the root's plane are the same.
                if seat.shared && face < 0.0 {
                    continue;
                }
                if let Some((depth, _)) = depth_under(wing, side, u, hit.z, p) {
                    excess = excess.max(depths[i] - depth);
                }
            }
        }
    }
    let past = (low < -PAST && !seat.shared) || high > wing.half_span() + PAST;
    (excess, past)
}

/// The two sides' depths under the wing's surface.
fn depths(shape: &RibShape) -> [f64; 2] {
    [
        shape.upper_allowance + shape.clearance,
        shape.lower_allowance + shape.clearance,
    ]
}

/// The outline of the rib in `seat`.
pub fn flat_outline(wing: &Wing, seat: &Seat, shape: &RibShape) -> Result<RibOutline, String> {
    check(shape)?;
    let cutter = Cutter::new(wing, seat.plane, seat.normal, seat.at[2]);
    let trimmed = Trimmed::new(cutter, shape)?;
    let level = cutter.is_level();
    let sides = [
        side_splines(&trimmed, 0, level)?,
        side_splines(&trimmed, 1, level)?,
    ];
    let (edge_excess, past_end) = faces(wing, seat, &trimmed, depths(shape));
    Ok(RibOutline {
        plane: seat.plane,
        segments: outline(&sides, &trimmed.front, &trimmed.rear),
        edge_excess,
        past_end,
    })
}

/// A surface patch of a rib: non-rational B-spline, as
/// `mitcad_model_base::kernel::SurfacePatch`.
#[derive(Debug, Clone, PartialEq)]
pub struct RibSurface {
    /// `upper`, `lower`, `nose`, `front`, `rear`, `trailing_edge`; the
    /// second one along the thickness, outwards, is `upper2`, ….
    pub name: String,
    pub u_degree: u32,
    pub v_degree: u32,
    pub nu: usize,
    pub nv: usize,
    /// The pole (i, j), i along u, at `i * nv + j`.
    pub poles: Vec<[f64; 3]>,
    pub u_knots: Vec<f64>,
    pub u_mults: Vec<u32>,
    pub v_knots: Vec<f64>,
    pub v_mults: Vec<u32>,
}

/// A plane end of a conforming rib.
#[derive(Debug, Clone, PartialEq)]
pub struct RibFace {
    pub plane: Plane,
    /// As [`RibOutline::segments`].
    pub outline: Vec<NamedSegment>,
}

/// A conforming rib: surfaces and two plane faces that close into a solid.
#[derive(Debug, Clone, PartialEq)]
pub struct RibSolid {
    pub surfaces: Vec<RibSurface>,
    /// The inner and the outer face.
    pub faces: [RibFace; 2],
    /// The rib is what lies of the solid between its two parallel planes:
    /// set for a leaning rib across a panel boundary, whose solid is longer.
    /// None: the solid is the rib.
    pub between: Option<[Plane; 2]>,
    /// How far the surfaces were found from the envelope at most, mm.
    pub deviation: f64,
    pub past_end: bool,
}

/// A part of a conforming rib between two parallel planes, given by their
/// distances from its first plane, with sections at even distances: two for
/// a ruled part, four for a cubic one.
#[derive(Debug, Clone, Copy)]
struct Slab {
    from: f64,
    to: f64,
    sections: usize,
    /// How far the cubic part that this one is a half of was from the
    /// envelope; infinite for one that is no half.
    whole: f64,
}

impl Slab {
    fn at(&self, share: f64) -> f64 {
        self.from + (self.to - self.from) * share
    }
}

/// Parallel planes through the wing.
struct Stack<'a> {
    first: Cutter<'a>,
    /// The first plane's place along z, and how far a millimeter along the
    /// normal goes on along z.
    z: f64,
    rise: f64,
}

impl<'a> Stack<'a> {
    fn plane(&self, at: f64) -> Plane {
        self.first.plane.moved(self.first.normal, at)
    }

    fn cut(&self, at: f64, shape: &RibShape) -> Result<Trimmed<'a>, String> {
        let first = &self.first;
        let z = self.z + at * self.rise;
        Trimmed::new(
            Cutter::new(first.wing, self.plane(at), first.normal, z),
            shape,
        )
    }
}

/// The sections' curves of a whole stack on common knots.
struct Rows {
    /// By slab and section: the upper and the lower spline.
    splines: Vec<Vec<[Nurbs; 2]>>,
    front: Vec<Vec<Vec<Closing>>>,
    rear: Vec<Vec<Vec<Closing>>>,
}

/// What a cubic through four points at even places has as control points; a
/// line has its ends.
pub(crate) fn bezier(row: &[Vec3]) -> Vec<Vec3> {
    let [a, b, c, d] = row else {
        return row.to_vec();
    };
    let mix = |parts: [f64; 4]| -> Vec3 {
        [0, 1, 2].map(|k: usize| {
            (parts[0] * a[k] + parts[1] * b[k] + parts[2] * c[k] + parts[3] * d[k]) / 6.0
        })
    };
    vec![
        *a,
        mix([-5.0, 18.0, -9.0, 2.0]),
        mix([2.0, -9.0, 18.0, -5.0]),
        *d,
    ]
}

/// The point at `share` of a row of sections' points.
pub(crate) fn between(row: &[Vec2], share: f64) -> Vec2 {
    let n = row.len() - 1;
    let at = |i: usize| i as f64 / n as f64;
    let mut sum = [0.0; 2];
    for (i, p) in row.iter().enumerate() {
        let part: f64 = (0..=n)
            .filter(|j| *j != i)
            .map(|j| (share - at(j)) / (at(i) - at(j)))
            .product();
        sum = vec2::add(sum, vec2::scale(*p, part));
    }
    sum
}

/// How far `p` is from a curve near its parameter `w`.
fn distance(curve: &SideCurve<'_>, p: Vec2, mut w: f64) -> Result<f64, String> {
    const STEP: f64 = 1e-5;
    let mut best = f64::INFINITY;
    for _ in 0..5 {
        let away = vec2::sub(p, curve.at(w)?);
        best = best.min(vec2::norm(away));
        let (low, high) = ((w - STEP).max(0.0), (w + STEP).min(1.0));
        let slope = vec2::scale(
            vec2::sub(curve.at(high)?, curve.at(low)?),
            1.0 / (high - low),
        );
        let speed = vec2::dot(slope, slope);
        if speed <= 0.0 {
            break;
        }
        w = (w + vec2::dot(away, slope) / speed).clamp(0.0, 1.0);
    }
    Ok(best)
}

/// The point of a side at a share of its own range: by it the sections' ends
/// lie on each other.
fn at_share(trimmed: &Trimmed<'_>, i: usize, share: f64) -> Result<Vec2, String> {
    let [from, to] = trimmed.range[i];
    trimmed.curves[i].at(from + share * (to - from))
}

impl Stack<'_> {
    fn rows(&self, slabs: &[Slab], shape: &RibShape) -> Result<Rows, String> {
        let mut cuts = Vec::with_capacity(slabs.len());
        for slab in slabs {
            let last = (slab.sections - 1) as f64;
            cuts.push(
                (0..slab.sections)
                    .map(|i| self.cut(slab.at(i as f64 / last), shape))
                    .collect::<Result<Vec<_>, _>>()?,
            );
        }
        let all: Vec<&Trimmed<'_>> = cuts.iter().flatten().collect();
        let names = |pieces: &[Closing]| pieces.iter().map(|p| p.name).collect::<Vec<_>>();
        let same = |t: &&Trimmed<'_>| {
            names(&t.front) == names(&all[0].front) && names(&t.rear) == names(&all[0].rear)
        };
        if !all.iter().all(same) {
            return Err(
                "the nose or the tail of a conforming rib changes its kind within the rib's \
                 thickness: make the rib flat, or change its allowances or setbacks a little"
                    .to_owned(),
            );
        }
        let mut sides: Vec<Vec<Nurbs>> = Vec::with_capacity(2);
        for i in 0..2 {
            let curves: Vec<_> = all
                .iter()
                .map(|t| move |share: f64| at_share(t, i, share))
                .collect();
            let curves: Vec<CurveFn<'_>> = curves.iter().map(|f| f as CurveFn<'_>).collect();
            let [from, to] = all[0].range[i];
            let knots: Vec<f64> = all[0]
                .knots
                .iter()
                .map(|k| (k - from) / (to - from))
                .collect();
            let tolerance = FIT_TOLERANCE * all[0].chord;
            let mut splines = fit(&curves, stations_between(&knots, 0.0, 1.0), tolerance)?;
            for (spline, t) in splines.iter_mut().zip(&all) {
                join_ends(std::slice::from_mut(spline), t.corners[i]);
            }
            sides.push(splines);
        }
        let (Some(lower), Some(upper)) = (sides.pop(), sides.pop()) else {
            return Err("a conforming rib could not be made".to_owned());
        };
        let mut pairs = upper.into_iter().zip(lower).map(|(u, l)| [u, l]);
        let splines = slabs
            .iter()
            .map(|s| pairs.by_ref().take(s.sections).collect())
            .collect();
        let pieces = |pick: fn(&Trimmed<'_>) -> Vec<Closing>| {
            cuts.iter()
                .map(|slab| slab.iter().map(pick).collect())
                .collect()
        };
        Ok(Rows {
            splines,
            front: pieces(|t| t.front.clone()),
            rear: pieces(|t| t.rear.clone()),
        })
    }

    /// How far a slab's surfaces are from the envelope between its sections,
    /// and its corners from where a cut or a trailing edge ends them.
    fn deviation(&self, slab: &Slab, rows: &[[Nurbs; 2]], shape: &RibShape) -> Result<f64, String> {
        const ROUND: usize = 32;
        let shares: &[f64] = if slab.sections == 2 {
            &[0.5]
        } else {
            &[1.0 / 6.0, 0.5, 5.0 / 6.0]
        };
        let mut far = 0.0f64;
        for share in shares {
            let cut = self.cut(slab.at(*share), shape)?;
            let closed = [&cut.front, &cut.rear].map(|pieces| !pieces.is_empty());
            for (i, curve) in cut.curves.iter().enumerate() {
                let [from, to] = cut.range[i];
                for k in 0..=ROUND {
                    let s = k as f64 / ROUND as f64;
                    let row: Vec<Vec2> = rows.iter().map(|r| r[i].point(s)).collect();
                    let p = between(&row, *share);
                    far = far.max(distance(curve, p, from + s * (to - from))?);
                    // One that slid along the curve is on it, but not at
                    // its place.
                    for (end, at) in [0, ROUND].into_iter().enumerate() {
                        if k == at && closed[end] {
                            far = far.max(vec2::distance(p, cut.corners[i][end]));
                        }
                    }
                }
            }
        }
        Ok(far)
    }

    /// The surfaces of a slab; `mirrored`: its image in the first plane.
    fn surfaces(&self, slab: &Slab, k: usize, rows: &Rows, mirrored: bool) -> Vec<RibSurface> {
        let last = (slab.sections - 1) as f64;
        let planes: Vec<Plane> = (0..slab.sections)
            .map(|j| {
                let at = slab.at(j as f64 / last);
                self.plane(if mirrored { -at } else { at })
            })
            .collect();
        let v_degree = slab.sections as u32 - 1;
        let surface = |name: &'static str, lines: Vec<Vec<Vec2>>, spline: Option<&Nurbs>| {
            // `lines` by section, then along u.
            let nu = lines[0].len();
            let mut poles = Vec::with_capacity(nu * planes.len());
            for i in 0..nu {
                let row: Vec<Vec3> = planes
                    .iter()
                    .zip(&lines)
                    .map(|(plane, line)| plane.point(line[i]))
                    .collect();
                poles.extend(bezier(&row));
            }
            let (u_knots, u_mults) = match spline {
                Some(spline) => spline.distinct_knots(),
                None => (vec![0.0, 1.0], vec![2, 2]),
            };
            RibSurface {
                name: name.to_owned(),
                u_degree: spline.map_or(1, |s| s.degree as u32),
                v_degree,
                nu,
                nv: planes.len(),
                poles,
                u_knots,
                u_mults,
                v_knots: vec![0.0, 1.0],
                v_mults: vec![v_degree + 1; 2],
            }
        };
        let mut surfaces = Vec::new();
        for (i, name) in ["upper", "lower"].into_iter().enumerate() {
            let sections = &rows.splines[k];
            let lines = sections.iter().map(|s| s[i].control.clone()).collect();
            surfaces.push(surface(name, lines, Some(&sections[0][i])));
        }
        for pieces in [&rows.front[k], &rows.rear[k]] {
            for (i, piece) in pieces[0].iter().enumerate() {
                let lines = pieces.iter().map(|s| vec![s[i].from, s[i].to]).collect();
                surfaces.push(surface(piece.name, lines, None));
            }
        }
        surfaces
    }

    fn face(&self, slab: &Slab, k: usize, j: usize, rows: &Rows, mirrored: bool) -> RibFace {
        let at = slab.at(j as f64 / (slab.sections - 1) as f64);
        let [upper, lower] = &rows.splines[k][j];
        RibFace {
            plane: self.plane(if mirrored { -at } else { at }),
            outline: outline(
                &[vec![upper.clone()], vec![lower.clone()]],
                &rows.front[k][j],
                &rows.rear[k][j],
            ),
        }
    }
}

/// The solid of the conforming rib in `seat`.
///
/// It goes through the envelope's sections in the rib's two faces and at a
/// panel boundary between them, straight between two where the envelope is
/// straight. On a panel that twists or whose chord bends it is a cubic
/// through four, and through more of them in halves until it is within twice
/// the sections' tolerance: as near the envelope as [`RibSolid::deviation`]
/// says. Without allowances that is the wing's own
/// surface within the sections' tolerance. At a boundary the envelope's
/// surfaces meet within a few hundredths of the allowance of its plane,
/// where the rib has the edge.
pub fn conforming(wing: &Wing, seat: &Seat, shape: &RibShape) -> Result<RibSolid, String> {
    /// How often the slabs are made finer.
    const ROUNDS: usize = 9;
    /// A half that is off by more than this share of what the whole was
    /// comes no nearer in halves of its own.
    const NO_NEARER: f64 = 0.8;
    check(shape)?;
    let half = 0.5 * seat.thickness;
    let middle = Cutter::new(wing, seat.plane, seat.normal, seat.at[2]);
    let trimmed = Trimmed::new(middle, shape)?;
    let chord = trimmed.chord;
    let (_, past_end) = faces(wing, seat, &trimmed, depths(shape));
    let mut between = None;
    let (stack, length) = if middle.is_level() {
        let from = if seat.shared { 0.0 } else { seat.at[2] - half };
        let length = if seat.shared { half } else { seat.thickness };
        (level_stack(wing, from), length)
    } else {
        let stack = Stack {
            first: Cutter::new(
                wing,
                seat.plane.moved(seat.normal, -half),
                seat.normal,
                seat.at[2] - half * seat.normal[2],
            ),
            z: seat.at[2] - half * seat.normal[2],
            rise: seat.normal[2],
        };
        let ends = [stack.cut(0.0, shape)?, stack.cut(seat.thickness, shape)?];
        let mut panels = ends
            .iter()
            .flat_map(|t| &t.curves)
            .map(SideCurve::one_panel);
        let first = panels.next().flatten();
        if first.is_some() && panels.all(|p| p == first) {
            (stack, seat.thickness)
        } else {
            // The solid of level sections all round it, to be cut off at the
            // rib's planes.
            between = Some([stack.plane(0.0), stack.plane(seat.thickness)]);
            let (low, high) = extent(&stack, &ends, seat.thickness)?;
            (level_stack(wing, low), high - low)
        }
    };
    let mut slabs = slabs(wing, &stack, length);
    let tolerance = |chord: f64| 2.0 * FIT_TOLERANCE * chord;
    let mut round = 0;
    let (rows, deviation) = loop {
        let rows = stack.rows(&slabs, shape)?;
        let far = slabs
            .iter()
            .zip(&rows.splines)
            .map(|(slab, rows)| stack.deviation(slab, rows, shape))
            .collect::<Result<Vec<f64>, _>>()?;
        let most = far.iter().copied().fold(0.0, f64::max);
        round += 1;
        // At a panel boundary the envelope's edge is not quite in its plane:
        // finer slabs come no nearer there, and what is left is reported.
        // The other slabs go on.
        let done = |slab: &Slab, far: f64| far <= tolerance(chord) || far > NO_NEARER * slab.whole;
        if round > ROUNDS || slabs.iter().zip(&far).all(|(slab, far)| done(slab, *far)) {
            break (rows, most);
        }
        let mut finer = Vec::with_capacity(2 * slabs.len());
        for (slab, far) in slabs.iter().zip(&far) {
            if done(slab, *far) {
                finer.push(*slab);
            } else if slab.sections == 2 {
                finer.push(Slab {
                    sections: 4,
                    ..*slab
                });
            } else {
                let half = slab.at(0.5);
                let slab = Slab {
                    whole: *far,
                    ..*slab
                };
                finer.push(Slab { to: half, ..slab });
                finer.push(Slab { from: half, ..slab });
            }
        }
        slabs = finer;
    };
    let mut by_slab: Vec<Vec<RibSurface>> = Vec::new();
    if seat.shared {
        for (k, slab) in slabs.iter().enumerate().rev() {
            by_slab.push(stack.surfaces(slab, k, &rows, true));
        }
    }
    for (k, slab) in slabs.iter().enumerate() {
        by_slab.push(stack.surfaces(slab, k, &rows, false));
    }
    let surfaces = by_slab
        .into_iter()
        .enumerate()
        .flat_map(|(i, surfaces)| {
            surfaces.into_iter().map(move |s| RibSurface {
                name: numbered(&s.name, i),
                ..s
            })
        })
        .collect();
    let last = slabs.len() - 1;
    let outer = stack.face(&slabs[last], last, slabs[last].sections - 1, &rows, false);
    let inner = if seat.shared {
        stack.face(&slabs[last], last, slabs[last].sections - 1, &rows, true)
    } else {
        stack.face(&slabs[0], 0, 0, &rows, false)
    };
    Ok(RibSolid {
        surfaces,
        faces: [inner, outer],
        between,
        deviation,
        past_end,
    })
}

fn level_stack(wing: &Wing, z: f64) -> Stack<'_> {
    Stack {
        first: Cutter::level(wing, z),
        z,
        rise: 1.0,
    }
}

/// How far along z a leaning rib with these two faces reaches, and a little
/// more.
fn extent(
    stack: &Stack<'_>,
    ends: &[Trimmed<'_>; 2],
    thickness: f64,
) -> Result<(f64, f64), String> {
    const MORE: f64 = 1.0;
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    for (cut, at) in ends.iter().zip([0.0, thickness]) {
        let plane = stack.plane(at);
        for (curve, [from, to]) in cut.curves.iter().zip(cut.range) {
            for k in 0..=MEASURED {
                let p = curve.at(from + (to - from) * k as f64 / MEASURED as f64)?;
                let z = plane.point(p)[2];
                (low, high) = (low.min(z), high.max(z));
            }
        }
    }
    let more = MORE + 0.05 * (high - low);
    Ok((low - more, high + more))
}

/// The slabs of a stack `length` thick: one on each panel.
fn slabs(wing: &Wing, stack: &Stack<'_>, length: f64) -> Vec<Slab> {
    let mut ends = vec![0.0];
    if stack.first.is_level() {
        let panels = wing.panels();
        ends.extend(
            panels[..panels.len() - 1]
                .iter()
                .map(|p| p.end - stack.z)
                .filter(|at| *at > 1e-6 && *at < length - 1e-6),
        );
    }
    ends.push(length);
    ends.windows(2)
        .map(|w| Slab {
            from: w[0],
            to: w[1],
            sections: 2,
            whole: f64::INFINITY,
        })
        .collect()
}
