// SPDX-License-Identifier: MIT
//! A plane's section of the wing's surfaces offset by the skin's allowances
//! (`docs/wings.md`, "The envelope").
//!
//! A point of the offset surface is the wing's point less the allowance
//! along the normal there. For each parameter `u` of the section curves
//! the place `z` whose offset point lies in the plane is solved for, so the
//! curve is exact at every parameter.
//!
//! **Panel boundaries.** Every panel's surface goes on straight past its
//! ends, and so does its offset. Near a boundary both panels' curves are
//! candidates: where the wing's surface has a ridge along the boundary the
//! deeper one is the envelope's, where it has a valley the shallower one.
//! Where the choice changes, the curve goes over from one to the other at
//! their crossing.
//!
//! **Ends.** The upper and the lower curve end where they cross, in front of
//! the trailing edge and, for an allowance beyond the nose's radius, behind
//! the leading edge, whose loop is cut off. Two allowances that differ meet
//! at the nose in a step along its normal.

use mitcad_sketch::geometry::Nurbs;
use mitcad_vec3::vec2::{self, Vec2};
use mitcad_vec3::{Vec3, add_scaled, cross, dot, sub, unit};

use crate::layout::Plane;
use crate::spec::{RibShape, Side};
use crate::wing::Wing;

/// How near a solved point is to the plane, mm.
const ON_PLANE: f64 = 1e-10;
/// How near one point two curves meet, mm.
const MEETING: f64 = 1e-9;
/// The same, when rounding allows no better.
const MEETING_AT_WORST: f64 = 1e-7;
/// Curves nearer to each other than this are not told apart, mm.
const TIE: f64 = 1e-8;
/// Even parameters each curve is looked at.
const PARTS: usize = 48;
/// Nearer the nose the parameter halves this many times more.
const NOSE_PARTS: i32 = 8;
/// The least height of a rib, as a share of its chord.
const LEAST_HEIGHT: f64 = 1e-6;

const NO_CUT: &str = "the plane of a rib does not cut the wing's surface cleanly: turn the rib \
     less against the wing's root";
const COLLAPSED: &str = "the skin allowances, the setbacks and the clearance leave nothing of a \
     rib: use smaller ones, or thicker airfoils";
const FOLDED: &str = "a skin allowance is larger than the wing's surface bends: use a smaller one";

/// A point where the offset surface of a panel goes through the plane.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Hit {
    /// In the plane's coordinates.
    pub(crate) p: Vec2,
    /// The section of the wing it belongs to.
    pub(crate) z: f64,
    /// The wing's normal there, outwards.
    pub(crate) normal: Vec3,
    du: Vec3,
}

/// The wing's surface point and its normal, outwards.
pub(crate) fn surface(
    wing: &Wing,
    panel: usize,
    side: Side,
    u: f64,
    z: f64,
) -> Option<([Vec3; 3], Vec3)> {
    let s = wing.surface(panel, side, u, z);
    let normal = match side {
        Side::Upper => cross(s.dz, s.du),
        Side::Lower => cross(s.du, s.dz),
    };
    Some(([s.at, s.du, s.dz], unit(normal)?))
}

/// A plane through the wing.
#[derive(Clone, Copy)]
pub(crate) struct Cutter<'a> {
    pub(crate) wing: &'a Wing,
    pub(crate) plane: Plane,
    pub(crate) normal: Vec3,
    /// Where along z it is, about.
    z: f64,
    /// Only this panel's surface counts, straight on past its ends; None:
    /// all, as they bound the wing.
    own: Option<usize>,
}

impl<'a> Cutter<'a> {
    pub(crate) fn new(wing: &'a Wing, plane: Plane, normal: Vec3, z: f64) -> Self {
        Self {
            wing,
            plane,
            normal,
            z,
            own: None,
        }
    }

    /// The same plane through the surface of one panel alone (None: of all).
    pub(crate) fn on(self, own: Option<usize>) -> Self {
        Self { own, ..self }
    }

    /// The plane parallel to the root at `z`.
    pub(crate) fn level(wing: &'a Wing, z: f64) -> Self {
        let plane = Plane {
            origin: [0.0, 0.0, z],
            x_axis: [1.0, 0.0, 0.0],
            y_axis: [0.0, 1.0, 0.0],
        };
        Self::new(wing, plane, [0.0, 0.0, 1.0], z)
    }

    /// Parallel to the root.
    pub(crate) fn is_level(&self) -> bool {
        self.normal[0] == 0.0 && self.normal[1] == 0.0
    }

    /// The offset point of `panel` at `u` in the plane.
    fn hit(&self, panel: usize, side: Side, u: f64, depth: f64) -> Option<Hit> {
        let mut z = self.z;
        let mut before: Option<(f64, f64)> = None;
        let mut best: Option<(f64, Hit)> = None;
        for _ in 0..20 {
            let ([at, du, dz], normal) = surface(self.wing, panel, side, u, z)?;
            let at = add_scaled(at, normal, -depth);
            let off = dot(sub(at, self.plane.origin), self.normal);
            if !off.is_finite() {
                return None;
            }
            if best.as_ref().is_none_or(|b| off.abs() < b.0) {
                let hit = Hit {
                    p: self.plane.coordinates(at),
                    z,
                    normal,
                    du,
                };
                best = Some((off.abs(), hit));
            }
            if off.abs() <= ON_PLANE {
                break;
            }
            // The normal turns a little along z too: from the second step on
            // the slope is measured.
            let mut slope = dot(dz, self.normal);
            if let Some((z0, off0)) = before {
                let measured = (off - off0) / (z - z0);
                if (0.5..2.0).contains(&(measured / slope)) {
                    slope = measured;
                }
            }
            before = Some((z, off));
            let next = z - off / slope;
            if !next.is_finite() {
                return None;
            }
            z = next;
        }
        best.filter(|b| b.0 <= MEETING_AT_WORST).map(|b| b.1)
    }
}

/// Where two curves meet near the parameters `u` and `v`.
pub(crate) fn meeting(
    a: &dyn Fn(f64) -> Option<Vec2>,
    b: &dyn Fn(f64) -> Option<Vec2>,
    u: f64,
    v: f64,
) -> Option<(f64, f64)> {
    const STEP: f64 = 1e-6;
    let slope = |f: &dyn Fn(f64) -> Option<Vec2>, x: f64| {
        let (low, high) = ((x - STEP).max(0.0), (x + STEP).min(1.0));
        Some(vec2::scale(
            vec2::sub(f(high)?, f(low)?),
            1.0 / (high - low),
        ))
    };
    let (mut u, mut v) = (u, v);
    for _ in 0..25 {
        let gap = vec2::sub(b(v)?, a(u)?);
        if vec2::norm(gap) <= MEETING {
            return Some((u, v));
        }
        let (da, db) = (slope(a, u)?, slope(b, v)?);
        let det = vec2::cross(da, db);
        let parallel = 1e-14 * vec2::norm(da) * vec2::norm(db);
        if det.is_nan() || det.abs() <= parallel {
            return None;
        }
        u = (u + vec2::cross(gap, db) / det).clamp(0.0, 1.0);
        v = (v + vec2::cross(gap, da) / det).clamp(0.0, 1.0);
    }
    (vec2::norm(vec2::sub(b(v)?, a(u)?)) <= MEETING_AT_WORST).then_some((u, v))
}

/// Where `f` is zero between `low` and `high`, whose values have opposite
/// signs: regula falsi that halves a value that stays (Illinois).
pub(crate) fn root(f: &dyn Fn(f64) -> Option<f64>, low: f64, high: f64) -> Option<f64> {
    let (mut a, mut b) = (low, high);
    let (mut fa, mut fb) = (f(a)?, f(b)?);
    for _ in 0..80 {
        if fb.abs() <= ON_PLANE || (b - a).abs() <= 1e-15 {
            break;
        }
        let mut c = b - fb * (b - a) / (fb - fa);
        if !(c > a.min(b) && c < a.max(b)) {
            c = 0.5 * (a + b);
        }
        let fc = f(c)?;
        if (fc < 0.0) == (fb < 0.0) {
            fa *= 0.5;
        } else {
            (a, fa) = (b, fb);
        }
        (b, fb) = (c, fc);
    }
    Some(b)
}

/// A part of a side's curve on one panel: the curve's own parameters `w`
/// and the panel's `u` they stand for.
#[derive(Debug, Clone, Copy)]
struct Part {
    w: [f64; 2],
    u: [f64; 2],
    panel: usize,
}

/// The upper or the lower surface's offset in a plane, from the leading edge
/// (0) to the trailing edge (1).
pub(crate) struct SideCurve<'a> {
    cutter: Cutter<'a>,
    side: Side,
    depth: f64,
    parts: Vec<Part>,
    /// The section's own curve, where there is nothing to solve.
    exact: Option<Nurbs>,
    /// The parameters it was looked at.
    looked: Vec<f64>,
    /// The curve there.
    points: Vec<Vec2>,
}

/// The parameters a curve is looked at, closer together at the nose.
fn parameters() -> Vec<f64> {
    let part = 1.0 / PARTS as f64;
    let mut w = vec![0.0];
    w.extend((1..=NOSE_PARTS).rev().map(|i| part * 0.5f64.powi(i)));
    w.extend((1..=PARTS).map(|i| i as f64 * part));
    w
}

impl<'a> SideCurve<'a> {
    pub(crate) fn new(cutter: Cutter<'a>, side: Side, depth: f64) -> Result<Self, String> {
        Self::looked_at(cutter, side, depth, parameters())
    }

    /// The curve for its heights from `x` on, in a plane parallel to the
    /// root. An allowance larger than the nose's radius folds the curve at
    /// the nose, where the panels' curves cannot be told apart: what lies
    /// behind does not need that part, so it is not looked at.
    pub(crate) fn behind(
        cutter: Cutter<'a>,
        side: Side,
        depth: f64,
        x: f64,
    ) -> Result<Self, String> {
        let mut looked = parameters();
        let section = cutter.wing.section(cutter.z)?;
        let spline = match side {
            Side::Upper => &section.upper,
            Side::Lower => &section.lower,
        };
        // A point goes at most the depth aft with the allowance, and less
        // than once more with the sweep between its section and the plane.
        let first = looked
            .iter()
            .rposition(|w| spline.point(*w)[0] + 2.0 * depth <= x)
            .unwrap_or(0);
        looked.drain(..first);
        Self::looked_at(cutter, side, depth, looked)
    }

    fn looked_at(
        cutter: Cutter<'a>,
        side: Side,
        depth: f64,
        looked: Vec<f64>,
    ) -> Result<Self, String> {
        let wing = cutter.wing;
        let home = cutter.own.unwrap_or_else(|| wing.panel_at(cutter.z));
        let mut curve = Self {
            cutter,
            side,
            depth,
            parts: vec![Part {
                w: [0.0, 1.0],
                u: [0.0, 1.0],
                panel: home,
            }],
            exact: None,
            looked,
            points: Vec::new(),
        };
        let end = wing.panels()[wing.panels().len() - 1].end;
        if depth == 0.0 && cutter.is_level() && (0.0..=end).contains(&cutter.z) {
            let section = wing.section(cutter.z)?;
            let spline = match side {
                Side::Upper => section.upper,
                Side::Lower => section.lower,
            };
            curve.points = curve.looked.iter().map(|w| spline.point(*w)).collect();
            curve.exact = Some(spline);
            return Ok(curve);
        }
        curve.split().ok_or_else(|| NO_CUT.to_owned())?;
        curve.points = curve
            .looked
            .iter()
            .map(|w| curve.at(*w))
            .collect::<Result<_, _>>()?;
        Ok(curve)
    }

    /// The parts on the panels the plane goes through.
    fn split(&mut self) -> Option<()> {
        let looked = self.looked.clone();
        let mut now = self.select(*looked.first()?, self.parts[0].panel)?;
        self.parts[0].panel = now;
        for w in looked.windows(2) {
            let mut low = w[0];
            // One change after the other, each at the first place found.
            for _ in 0..2 * self.cutter.wing.panels().len() {
                let mut next = self.select(w[1], now)?;
                if next == now {
                    break;
                }
                let mut high = w[1];
                for _ in 0..40 {
                    let middle = 0.5 * (low + high);
                    let there = self.select(middle, now)?;
                    if there == now {
                        low = middle;
                    } else {
                        (high, next) = (middle, there);
                    }
                }
                let (u, v) = self.change(now, next, high)?;
                let last = self.parts.last_mut()?;
                // A later part starts where the change is, whatever was
                // found before it.
                last.w[1] = u.max(last.w[0]);
                last.u[1] = u;
                let start = last.w[1];
                self.parts.push(Part {
                    w: [start, 1.0],
                    u: [v, 1.0],
                    panel: next,
                });
                (now, low) = (next, high);
            }
        }
        Some(())
    }

    fn hit(&self, panel: usize, u: f64) -> Option<Hit> {
        self.cutter.hit(panel, self.side, u, self.depth)
    }

    /// The panel whose surface is the envelope's at `u`; `before` is the one
    /// beside, kept where two are the same.
    fn select(&self, u: f64, before: usize) -> Option<usize> {
        if self.cutter.own.is_some() {
            return self.cutter.own;
        }
        let panels = self.cutter.wing.panels();
        // An offset point lies at most the depth away from its own section.
        let near = self.depth + 1e-9;
        let mut panel = before;
        for _ in 0..2 * panels.len() {
            let z = self.hit(panel, u)?.z;
            let (start, end) = (panels[panel].start, panels[panel].end);
            let (first, last) = (panel == 0, panel + 1 == panels.len());
            if !last && z > end + near {
                panel += 1;
            } else if !first && z < start - near {
                panel -= 1;
            } else if !last && z >= end - near {
                return self.of_two(u, panel, before);
            } else if !first && z <= start + near {
                return self.of_two(u, panel - 1, before);
            } else {
                break;
            }
        }
        Some(panel)
    }

    /// The offset point of `other` square to the curve of `panel` at `u`:
    /// its parameter, and how far outside that curve it is.
    fn beside(&self, panel: usize, other: usize, u: f64) -> Option<(f64, f64)> {
        let plane = &self.cutter.plane;
        let hit = self.hit(panel, u)?;
        let run = plane.along(hit.du);
        let speed = vec2::norm(run);
        let mut along = vec2::unit(plane.along(cross(hit.normal, self.cutter.normal)))?;
        if vec2::dot(along, run) < 0.0 {
            along = vec2::scale(along, -1.0);
        }
        let out = vec2::unit(plane.along(hit.normal))?;
        let mut v = u;
        let mut before: Option<(f64, f64)> = None;
        for _ in 0..12 {
            let gap = vec2::sub(self.hit(other, v)?.p, hit.p);
            let off = vec2::dot(gap, along);
            if off.abs() <= MEETING {
                return Some((v, vec2::dot(gap, out)));
            }
            let mut slope = speed;
            if let Some((v0, off0)) = before {
                let measured = (off - off0) / (v - v0);
                if (0.2..5.0).contains(&(measured / slope)) {
                    slope = measured;
                }
            }
            before = Some((v, off));
            v -= off / slope;
            // Only in a loop at the nose, which is cut off.
            if v.is_nan() || (v - u).abs() > 0.05 {
                return None;
            }
        }
        None
    }

    /// Which of `inner` and the panel outside it is the envelope's near
    /// their boundary.
    fn of_two(&self, u: f64, inner: usize, before: usize) -> Option<usize> {
        let outer = inner + 1;
        let before = if before == outer { outer } else { inner };
        let Some((_, outside)) = self.beside(inner, outer, u) else {
            return Some(before);
        };
        if outside.abs() <= TIE {
            return Some(before);
        }
        let wing = self.cutter.wing;
        let z = wing.panels()[inner].end;
        let (_, normal) = surface(wing, inner, self.side, u, z)?;
        let ([_, _, on], _) = surface(wing, outer, self.side, u, z)?;
        // The outer panel falls away from the inner one's plane: a ridge.
        let ridge = dot(on, normal) < 0.0;
        Some(if ridge == (outside < 0.0) {
            outer
        } else {
            inner
        })
    }

    /// Where the curve goes over from one panel to the next near `u`: the
    /// parameters of both.
    fn change(&self, from: usize, to: usize, u: f64) -> Option<(f64, f64)> {
        let v = self.beside(from, to, u).map_or(u, |b| b.0);
        let a = |x: f64| self.hit(from, x).map(|h| h.p);
        let b = |x: f64| self.hit(to, x).map(|h| h.p);
        let met =
            meeting(&a, &b, u, v).filter(|(p, q)| (p - u).abs() <= 0.03 && (q - v).abs() <= 0.03);
        if met.is_some() {
            return met;
        }
        // Curves that run into each other have no crossing to find.
        let gap = vec2::distance(a(u)?, b(v)?);
        (gap <= 1e-3 * self.depth.max(1e-3)).then_some((u, v))
    }

    fn part(&self, w: f64) -> (&Part, f64) {
        let part = self
            .parts
            .iter()
            .find(|p| w <= p.w[1])
            .unwrap_or(&self.parts[self.parts.len() - 1]);
        let length = part.w[1] - part.w[0];
        let share = if length > 0.0 {
            (w - part.w[0]) / length
        } else {
            0.0
        };
        (part, part.u[0] + share * (part.u[1] - part.u[0]))
    }

    /// The offset point at `w` with the wing's panel and parameter it
    /// belongs to.
    pub(crate) fn foot(&self, w: f64) -> Option<(usize, f64, Hit)> {
        let (part, u) = self.part(w);
        Some((part.panel, u, self.hit(part.panel, u)?))
    }

    fn try_at(&self, w: f64) -> Option<Vec2> {
        match &self.exact {
            Some(spline) => Some(spline.point(w)),
            None => self.foot(w).map(|f| f.2.p),
        }
    }

    pub(crate) fn at(&self, w: f64) -> Result<Vec2, String> {
        self.try_at(w).ok_or_else(|| NO_CUT.to_owned())
    }

    /// The panel it lies on when that is one.
    pub(crate) fn one_panel(&self) -> Option<usize> {
        match &self.parts[..] {
            [part] => Some(part.panel),
            _ => None,
        }
    }

    /// Where it goes over from panel to panel, between `from` and `to`.
    pub(crate) fn changes(&self, from: f64, to: f64) -> Vec<f64> {
        self.parts[1..]
            .iter()
            .map(|p| p.w[0])
            .filter(|w| *w > from + 1e-9 && *w < to - 1e-9)
            .collect()
    }

    /// The section's own spline between two parameters, for a curve that is
    /// one.
    pub(crate) fn exact(&self, from: f64, to: f64) -> Option<Nurbs> {
        let spline = self.exact.as_ref()?;
        if from <= 0.0 && to >= 1.0 {
            return Some(spline.clone());
        }
        spline.piece(from, to)
    }

    /// The height of the curve at `x`, for a plane parallel to the root:
    /// behind the nose the curve has one point at each `x`.
    pub(crate) fn height(&self, x: f64) -> Option<f64> {
        let looked = &self.looked;
        let i = (1..looked.len())
            .rev()
            .find(|i| self.points[i - 1][0] <= x && x <= self.points[*i][0])?;
        let w = root(&|w| Some(self.try_at(w)?[0] - x), looked[i - 1], looked[i])?;
        Some(self.try_at(w)?[1])
    }

    /// Whether the offset runs back at the nose: the allowance is larger
    /// than the nose's radius.
    fn folds(&self) -> bool {
        self.exact.is_none()
            && self.foot(0.0).is_some_and(|(_, _, hit)| {
                let run = self.cutter.plane.along(hit.du);
                vec2::dot(vec2::sub(self.points[1], self.points[0]), run) < 0.0
            })
    }
}

/// A straight piece of an outline between the ends of its two curves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Closing {
    pub(crate) name: &'static str,
    pub(crate) from: Vec2,
    pub(crate) to: Vec2,
}

/// The envelope's outline in a plane, less what a rib leaves out.
pub(crate) struct Trimmed<'a> {
    /// The upper and the lower curve.
    pub(crate) curves: [SideCurve<'a>; 2],
    /// Where each starts and ends.
    pub(crate) range: [[f64; 2]; 2],
    /// The outline's corners where the curves start and end.
    pub(crate) corners: [[Vec2; 2]; 2],
    /// From the upper curve's start to the lower one's; empty where they
    /// start at one point.
    pub(crate) front: Vec<Closing>,
    /// From the lower curve's end to the upper one's.
    pub(crate) rear: Vec<Closing>,
    pub(crate) chord: f64,
    /// Those of the wing's section there: where a fit of the curves starts.
    pub(crate) knots: Vec<f64>,
}

/// The chord in the plane: where it starts, along it, across it, its length.
struct Chord {
    nose: Vec2,
    along: Vec2,
    length: f64,
}

impl Chord {
    /// Along the chord and across it.
    fn of(&self, p: Vec2) -> Vec2 {
        let d = vec2::sub(p, self.nose);
        [vec2::dot(d, self.along), vec2::cross(self.along, d)]
    }
}

/// Where two pieces cross, as shares of each.
fn cross_at(a: [Vec2; 2], b: [Vec2; 2]) -> Option<(f64, f64)> {
    let (r, s) = (vec2::sub(a[1], a[0]), vec2::sub(b[1], b[0]));
    let det = vec2::cross(r, s);
    if det == 0.0 {
        return None;
    }
    let q = vec2::sub(b[0], a[0]);
    let (t, u) = (vec2::cross(q, s) / det, vec2::cross(q, r) / det);
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some((t, u))
}

/// Where a polyline is over `x`, from its end: the place (its index and the
/// share of the piece) and the height.
fn over(points: &[Vec2], x: f64) -> Option<(f64, f64)> {
    (1..points.len()).rev().find_map(|i| {
        let (a, b) = (points[i - 1], points[i]);
        let within = (a[0] - x) * (b[0] - x) <= 0.0 && a[0] != b[0];
        within.then(|| {
            let share = (x - a[0]) / (b[0] - a[0]);
            ((i - 1) as f64 + share, a[1] + share * (b[1] - a[1]))
        })
    })
}

/// The parameter at a place of [`over`].
fn parameter(looked: &[f64], place: f64) -> f64 {
    let i = (place.max(0.0) as usize).min(looked.len() - 2);
    looked[i] + (place - i as f64) * (looked[i + 1] - looked[i])
}

/// The outline between `middle` and `end` stays where `room` is not
/// negative (it is positive in the middle): its new end.
fn clipped(
    curve: &SideCurve<'_>,
    room: &dyn Fn(Vec2) -> f64,
    middle: f64,
    end: f64,
) -> Result<f64, String> {
    const STEPS: usize = 24;
    if room(curve.at(end)?) >= -MEETING {
        return Ok(end);
    }
    let mut low = middle;
    for i in 1..=STEPS {
        let high = middle + (end - middle) * i as f64 / STEPS as f64;
        if room(curve.at(high)?) < 0.0 {
            return root(&|w| Some(room(curve.try_at(w)?)), low, high)
                .ok_or_else(|| NO_CUT.to_owned());
        }
        low = high;
    }
    Ok(end)
}

/// The straight pieces from `from` to `to`: a cut of the name `cut` where
/// `clip` says so, else the step `step` the curves had there. With one end
/// clipped alone the cut meets the step.
fn closing(
    [from, to]: [Vec2; 2],
    clip: [bool; 2],
    cut: &'static str,
    step: Option<(&'static str, [Vec2; 2])>,
    across: &dyn Fn(Vec2) -> f64,
) -> Vec<Closing> {
    let piece = |name, from, to| Closing { name, from, to };
    let pieces = match (clip, step) {
        ([true, true], _) => vec![piece(cut, from, to)],
        ([false, false], None) => Vec::new(),
        ([false, false], Some((name, _))) => vec![piece(name, from, to)],
        (_, None) => vec![piece(cut, from, to)],
        ([first, _], Some((name, [a, b]))) => {
            let (fa, fb) = (across(a), across(b));
            let share = if fa == fb { 0.5 } else { fa / (fa - fb) };
            let at = vec2::lerp(a, b, share.clamp(0.0, 1.0));
            if first {
                vec![piece(cut, from, at), piece(name, at, to)]
            } else {
                vec![piece(name, from, at), piece(cut, at, to)]
            }
        }
    };
    pieces
        .into_iter()
        .filter(|p| vec2::distance(p.from, p.to) > MEETING_AT_WORST)
        .collect()
}

impl<'a> Trimmed<'a> {
    pub(crate) fn new(cutter: Cutter<'a>, shape: &RibShape) -> Result<Self, String> {
        let clearance = shape.clearance;
        let depths = [
            shape.upper_allowance + clearance,
            shape.lower_allowance + clearance,
        ];
        let sides = [Side::Upper, Side::Lower];
        // The wing's own section in the plane: its ends and its chord.
        let mut own = [[[0.0; 2]; 2]; 2];
        let mut curves = Vec::with_capacity(2);
        for ((side, depth), ends) in sides.into_iter().zip(depths).zip(&mut own) {
            let curve = SideCurve::new(cutter, side, depth)?;
            let on = |w: f64| -> Result<Vec2, String> {
                if depth == 0.0 {
                    return curve.at(w);
                }
                let panel = curve.part(w).0.panel;
                let hit = cutter.hit(panel, side, w, 0.0);
                hit.map(|h| h.p).ok_or_else(|| NO_CUT.to_owned())
            };
            *ends = [on(0.0)?, on(1.0)?];
            curves.push(curve);
        }
        let (Some(lower), Some(upper)) = (curves.pop(), curves.pop()) else {
            return Err(NO_CUT.to_owned());
        };
        let nose = own[0][0];
        let to_tail = vec2::sub(vec2::lerp(own[0][1], own[1][1], 0.5), nose);
        let chord = Chord {
            nose,
            along: vec2::unit(to_tail).ok_or_else(|| NO_CUT.to_owned())?,
            length: vec2::norm(to_tail),
        };
        let wing = cutter.wing;
        let section = wing.section(cutter.z.clamp(0.0, wing.half_span()))?;
        let mut trimmed = Self::trim([upper, lower], &chord, [own[0][1], own[1][1]], shape)?;
        trimmed.knots = section.upper.distinct_knots().0;
        Ok(trimmed)
    }

    fn trim(
        curves: [SideCurve<'a>; 2],
        chord: &Chord,
        tail: [Vec2; 2],
        shape: &RibShape,
    ) -> Result<Self, String> {
        let looked = parameters();
        let last = looked.len() - 1;
        let clearance = shape.clearance;
        let front_cut = (shape.chord_start_ratio > 0.0 || shape.leading_edge_setback > 0.0)
            .then_some(
                shape.chord_start_ratio * chord.length + shape.leading_edge_setback + clearance,
            );
        let rear_cut = (shape.chord_end_ratio < 1.0 || shape.trailing_edge_setback > 0.0)
            .then_some(
                shape.chord_end_ratio * chord.length - shape.trailing_edge_setback - clearance,
            );
        let points = [0, 1].map(|i: usize| -> Vec<Vec2> {
            curves[i].points.iter().map(|p| chord.of(*p)).collect()
        });

        // The middle: the highest place within the cuts.
        let reach = |pick: fn(f64, f64) -> f64, start: f64| {
            points[0].iter().map(|p| p[0]).fold(start, pick)
        };
        let low = front_cut
            .unwrap_or(f64::NEG_INFINITY)
            .max(reach(f64::min, f64::INFINITY));
        let high = rear_cut
            .unwrap_or(f64::INFINITY)
            .min(reach(f64::max, f64::NEG_INFINITY));
        let mut middle = None;
        let mut highest = LEAST_HEIGHT * chord.length;
        for i in 1..64 {
            let x = low + (high - low) * f64::from(i) / 64.0;
            if let (Some(a), Some(b)) = (over(&points[0], x), over(&points[1], x))
                && a.1 - b.1 > highest
            {
                highest = a.1 - b.1;
                middle = Some([a.0, b.0]);
            }
        }
        let middle = middle
            .filter(|_| high > low)
            .ok_or_else(|| COLLAPSED.to_owned())?;
        let middle_at = middle.map(|place| parameter(&looked, place));

        // The crossings of the two curves nearest the middle.
        let mut crossings: [Option<[f64; 2]>; 2] = [None, None];
        for i in 0..last {
            let a = [points[0][i], points[0][i + 1]];
            for j in 0..last {
                let b = [points[1][j], points[1][j + 1]];
                let apart = a[0][0].max(a[1][0]) < b[0][0].min(b[1][0])
                    || b[0][0].max(b[1][0]) < a[0][0].min(a[1][0]);
                // Two curves that start or end at one point do not cross
                // there.
                let joined = (i == 0 && j == 0 && a[0] == b[0])
                    || (i + 1 == last && j + 1 == last && a[1] == b[1]);
                if apart || joined {
                    continue;
                }
                let Some((s, t)) = cross_at(a, b) else {
                    continue;
                };
                let at = [i as f64 + s, j as f64 + t];
                let before = [at[0] <= middle[0], at[1] <= middle[1]];
                match before {
                    [true, true] if crossings[0].is_none_or(|c| at[0] > c[0]) => {
                        crossings[0] = Some(at);
                    }
                    [false, false] if crossings[1].is_none_or(|c| at[0] < c[0]) => {
                        crossings[1] = Some(at);
                    }
                    _ => {}
                }
            }
        }
        let refine = |at: [f64; 2]| -> Result<[f64; 2], String> {
            let [u, v] = at.map(|place| parameter(&looked, place));
            let (a, b) = (|w| curves[0].try_at(w), |w| curves[1].try_at(w));
            meeting(&a, &b, u, v)
                .filter(|(p, q)| (p - u).abs() <= 0.05 && (q - v).abs() <= 0.05)
                .map(|(p, q)| [p, q])
                .ok_or_else(|| FOLDED.to_owned())
        };

        let mut range = [[0.0, 1.0]; 2];
        // At the nose: a crossing, one point, or a step along the normal.
        let mut nose_step = None;
        if let Some(at) = crossings[0] {
            let [u, v] = refine(at)?;
            (range[0][0], range[1][0]) = (u, v);
        } else {
            for (i, curve) in curves.iter().enumerate() {
                if curve.folds() {
                    range[i][0] = curve.behind_loop(&looked, middle[i])?;
                }
            }
            let ends = [curves[0].at(range[0][0])?, curves[1].at(range[1][0])?];
            if vec2::distance(ends[0], ends[1]) > MEETING_AT_WORST {
                nose_step = Some(("nose", ends));
            }
        }
        // At the tail: a crossing, one point, or the trailing edge.
        let mut tail_step = None;
        if let Some(at) = crossings[1] {
            let [u, v] = refine(at)?;
            (range[0][1], range[1][1]) = (u, v);
        } else if vec2::distance(tail[0], tail[1]) > MEETING_AT_WORST {
            let edge = vec2::unit(vec2::sub(tail[0], tail[1])).ok_or_else(|| NO_CUT.to_owned())?;
            // In front of the trailing edge's line.
            let before = |p: Vec2| vec2::cross(edge, vec2::sub(p, tail[1]));
            let mut back = clearance;
            for curve in &curves {
                back = back.max(before(curve.at(1.0)?));
            }
            let room = |p: Vec2| before(p) - back;
            for (i, curve) in curves.iter().enumerate() {
                range[i][1] = clipped(curve, &room, middle_at[i], 1.0)?;
            }
            let ends = [curves[1].at(range[1][1])?, curves[0].at(range[0][1])?];
            tail_step = Some(("trailing_edge", ends));
        }

        // The cuts square to the chord.
        let mut clip = [[false; 2]; 2];
        let behind = |p: Vec2| chord.of(p)[0] - front_cut.unwrap_or(f64::NEG_INFINITY);
        let ahead = |p: Vec2| rear_cut.unwrap_or(f64::INFINITY) - chord.of(p)[0];
        for (i, curve) in curves.iter().enumerate() {
            if front_cut.is_some() {
                let start = clipped(curve, &behind, middle_at[i], range[i][0])?;
                clip[0][i] = start != range[i][0];
                range[i][0] = start;
            }
            if rear_cut.is_some() {
                let end = clipped(curve, &ahead, middle_at[i], range[i][1])?;
                clip[1][i] = end != range[i][1];
                range[i][1] = end;
            }
        }

        let mut corners = [[[0.0; 2]; 2]; 2];
        for (i, curve) in curves.iter().enumerate() {
            corners[i] = [curve.at(range[i][0])?, curve.at(range[i][1])?];
            curve.check_folds(range[i], chord)?;
        }
        let front = closing(
            [corners[0][0], corners[1][0]],
            clip[0],
            "front",
            nose_step,
            &behind,
        );
        let rear = closing(
            [corners[1][1], corners[0][1]],
            [clip[1][1], clip[1][0]],
            "rear",
            tail_step,
            &ahead,
        );
        // One corner where nothing lies between the curves.
        for (end, pieces) in [&front, &rear].into_iter().enumerate() {
            if pieces.is_empty() && corners[0][end] != corners[1][end] {
                let one = vec2::lerp(corners[0][end], corners[1][end], 0.5);
                corners[0][end] = one;
                corners[1][end] = one;
            }
        }
        Ok(Self {
            curves,
            range,
            corners,
            front,
            rear,
            chord: chord.length,
            knots: Vec::new(),
        })
    }
}

impl SideCurve<'_> {
    /// Where a curve that runs back at the nose comes past the nose's
    /// normal again, before the place `middle`: what is in front of it is a
    /// loop.
    fn behind_loop(&self, looked: &[f64], middle: f64) -> Result<f64, String> {
        let folded = || FOLDED.to_owned();
        let (_, _, hit) = self.foot(0.0).ok_or_else(folded)?;
        let normal = vec2::unit(self.cutter.plane.along(hit.normal)).ok_or_else(folded)?;
        let start = self.points[0];
        let off = |p: Vec2| vec2::cross(normal, vec2::sub(p, start));
        let i = (2..=middle as usize)
            .rev()
            .find(|i| off(self.points[*i]) * off(self.points[i - 1]) <= 0.0)
            .ok_or_else(folded)?;
        root(&|w| Some(off(self.try_at(w)?)), looked[i - 1], looked[i]).ok_or_else(folded)
    }

    /// The curve runs along the wing's surface all the way, never back.
    fn check_folds(&self, range: [f64; 2], chord: &Chord) -> Result<(), String> {
        let looked = parameters();
        let mut kept = vec![chord.of(self.at(range[0])?)[0]];
        kept.extend(
            looked
                .iter()
                .zip(&self.points)
                .filter(|(w, _)| **w > range[0] + 0.01 && **w < range[1] - 1e-6)
                .map(|(_, p)| chord.of(*p)[0]),
        );
        kept.push(chord.of(self.at(range[1])?)[0]);
        // A nose under the chord's start runs forward a little at first.
        let slack = 0.01 * chord.length;
        let mut far = f64::NEG_INFINITY;
        for x in kept {
            if x < far - slack {
                return Err(FOLDED.to_owned());
            }
            far = far.max(x);
        }
        if range[1] - range[0] <= 1e-6 {
            return Err(COLLAPSED.to_owned());
        }
        Ok(())
    }
}
