// SPDX-License-Identifier: MIT
//! What each leg of a section's cutting line shows, and where the view
//! draws it (mitcad#6999): the kernel cuts and turns the bodies leg by leg
//! (mitcad#3954, mitcad#6983), and what the drawing works out itself
//! (shading, picks, threads, weld beads) asks here, so that both leave out
//! the same and lie on one another.
//!
//! What a leg shows is told as convex parts of the model's space
//! ([`LegPart`]): between the planes at its bends (an offset leg: within
//! its stretch), behind its own plane and no farther behind it than the
//! section's depth, without what a leg that is no neighbour of it shows. A
//! segment and a triangle are cut to them exactly.
//!
//! A straight section, and one limited to its line, has one part behind its
//! plane and the space past the line's ends (mitcad#7007): what it shows of
//! a body it leaves whole, and whether it leaves anything of one, is told
//! here for every section.

use mitcad_vec3::{add, cross, distance, dot, scale};

use crate::datum::Vec3;
use crate::drawing_view::{AlignedCut, CutPath, CutPlane, OffsetLeg, ViewSpec};
use crate::transform::Transform;

/// How near a plane a point counts as on it, mm.
const ON_PLANE: f64 = 1e-6;

/// How far round the line's start the parts of the legs' plane are looked
/// at to tell whether there is anything of one, mm.
const REACH: f64 = 1e6;

/// The least share of a triangle a piece of it has.
const LEAST_SHARE: f64 = 1e-12;

/// The share of a triangle its pieces may lack and still be all of it.
const ALL_BUT: f64 = 1e-9;

/// The least share of the triangle round [`REACH`] a part has.
const LEAST_PART: f64 = 1e-16;

/// The points where `n · p + c` is not negative.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Side {
    n: Vec3,
    c: f64,
}

impl Side {
    /// Beyond the plane through `at`, towards `n`.
    fn beyond(at: Vec3, n: Vec3) -> Self {
        Self { n, c: -dot(n, at) }
    }

    fn at(&self, p: Vec3) -> f64 {
        dot(self.n, p) + self.c
    }

    fn flipped(self) -> Self {
        Self {
            n: scale(self.n, -1.0),
            c: -self.c,
        }
    }

    /// Its plane moved `by` against its direction: the points at `-by` and
    /// more.
    fn moved(self, by: f64) -> Self {
        Self {
            c: self.c + by,
            ..self
        }
    }

    fn plus(self, other: Self) -> Self {
        Self {
            n: add(self.n, other.n),
            c: self.c + other.c,
        }
    }
}

/// A convex part of the model's space that a leg of a section shows
/// ([`ViewSpec::leg_parts`]).
#[derive(Debug, Clone, PartialEq)]
pub struct LegPart {
    sides: Vec<Side>,
}

/// A polygon within a triangle, each corner as its weights of the
/// triangle's corners.
pub type Weights = Vec<[f64; 3]>;

/// The corners of a triangle itself.
const WHOLE: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// The area of a piece in parts of its triangle's: twice the area in the
/// weights' plane, where the triangle's own is 1.
fn share_of(piece: &[[f64; 3]]) -> f64 {
    piece
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let q = &piece[(i + 1) % piece.len()];
            p[1] * q[2] - q[1] * p[2]
        })
        .sum::<f64>()
        .abs()
}

impl LegPart {
    /// The part beyond all of these planes, each through a point and toward
    /// a unit vector: of any space of three coordinates, as
    /// [`triangle_pieces`] cuts a triangle of the same space (mitcad#7142).
    pub fn beyond(planes: &[(Vec3, Vec3)]) -> Self {
        let sides = planes.iter().map(|(at, n)| Side::beyond(*at, *n)).collect();
        Self { sides }
    }

    /// This part on one more side.
    fn on(&self, side: Side) -> Self {
        let mut sides = self.sides.clone();
        sides.push(side);
        Self { sides }
    }

    /// Whether a model point lies in it, its sides with it.
    pub fn contains(&self, p: Vec3) -> bool {
        self.sides.iter().all(|s| s.at(p) >= -ON_PLANE)
    }

    /// Whether a model point lies in it and on none of its sides.
    fn holds_inside(&self, p: Vec3) -> bool {
        self.sides.iter().all(|s| s.at(p) > ON_PLANE)
    }

    /// The piece of the segment from `a` to `b` in it (parameters from 0
    /// to 1); None when it has no length there. A segment along one of its
    /// sides lies in it.
    fn piece(&self, a: Vec3, b: Vec3) -> Option<(f64, f64)> {
        let length = distance(a, b);
        let (mut from, mut to) = (0.0_f64, 1.0_f64);
        for side in &self.sides {
            let (v0, v1) = (side.at(a), side.at(b));
            if (v0 >= 0.0 && v1 >= 0.0) || (v0.abs() <= ON_PLANE && v1.abs() <= ON_PLANE) {
                continue;
            }
            if v0 <= 0.0 && v1 <= 0.0 {
                return None;
            }
            let t = v0 / (v0 - v1);
            if v0 < 0.0 {
                from = from.max(t);
            } else {
                to = to.min(t);
            }
        }
        if (to - from) * length <= ON_PLANE {
            return None;
        }
        // An end on a side is that end.
        if from * length <= ON_PLANE {
            from = 0.0;
        }
        if (1.0 - to) * length <= ON_PLANE {
            to = 1.0;
        }
        Some((from, to))
    }

    /// The piece of a triangle in it, when it is at least `least` of the
    /// triangle.
    fn of_triangle(&self, corners: &[Vec3; 3], least: f64) -> Option<Weights> {
        // Most parts have nothing of a triangle: those first, as cheaply as
        // it goes.
        let misses = |side: &Side| {
            let v = corners.map(|p| side.at(p));
            v.iter().all(|v| *v <= 0.0) && v.iter().any(|v| v.abs() > ON_PLANE)
        };
        if self.sides.iter().any(misses) {
            return None;
        }
        let mut out: Weights = WHOLE.to_vec();
        for side in &self.sides {
            let v = corners.map(|p| side.at(p));
            if v.iter().all(|v| *v >= 0.0) || v.iter().all(|v| v.abs() <= ON_PLANE) {
                continue;
            }
            let at = |w: &[f64; 3]| w[0] * v[0] + w[1] * v[1] + w[2] * v[2];
            let mut kept: Weights = Vec::with_capacity(out.len() + 1);
            for (i, p) in out.iter().enumerate() {
                let q = &out[(i + 1) % out.len()];
                let (vp, vq) = (at(p), at(q));
                if vp >= 0.0 {
                    kept.push(*p);
                }
                if (vp > 0.0 && vq < 0.0) || (vp < 0.0 && vq > 0.0) {
                    let t = vp / (vp - vq);
                    kept.push(std::array::from_fn(|k| p[k] + (q[k] - p[k]) * t));
                }
            }
            if kept.len() < 3 {
                return None;
            }
            out = kept;
        }
        (share_of(&out) > least).then_some(out)
    }
}

/// The pieces of the segment from `a` to `b` in `parts` (parameters from 0
/// to 1), in turn, those that meet joined.
pub fn segment_pieces(parts: &[LegPart], a: Vec3, b: Vec3) -> Vec<(f64, f64)> {
    let mut found: Vec<(f64, f64)> = parts.iter().filter_map(|part| part.piece(a, b)).collect();
    found.sort_by(|x, y| x.0.total_cmp(&y.0));
    let join = ON_PLANE / distance(a, b).max(ON_PLANE);
    let mut pieces: Vec<(f64, f64)> = Vec::new();
    for (from, to) in found {
        match pieces.last_mut() {
            Some(last) if from <= last.1 + join => last.1 = last.1.max(to),
            _ => pieces.push((from, to)),
        }
    }
    pieces
}

/// The pieces of a triangle in `parts`, which share no space, each a convex
/// polygon turning the way the triangle does; the triangle itself where all
/// of it lies in them (mitcad#7142), also one that only touches a side.
pub fn triangle_pieces(parts: &[LegPart], corners: &[Vec3; 3]) -> Vec<Weights> {
    let within = |part: &LegPart| corners.iter().all(|p| part.contains(*p));
    if parts.iter().any(within) {
        return vec![WHOLE.to_vec()];
    }
    let pieces: Vec<Weights> = parts
        .iter()
        .filter_map(|part| part.of_triangle(corners, LEAST_SHARE))
        .collect();
    if pieces.iter().map(|p| share_of(p)).sum::<f64>() > 1.0 - ALL_BUT {
        return vec![WHOLE.to_vec()];
    }
    pieces
}

/// Whether some of the segment from `a` to `b` lies within `parts`, not only
/// along their sides (mitcad#7007): what stands in front of a section's plane
/// and touches it has nothing behind it.
pub fn segment_enters(parts: &[LegPart], a: Vec3, b: Vec3) -> bool {
    parts.iter().any(|part| {
        part.piece(a, b).is_some_and(|(from, to)| {
            let t = (from + to) / 2.0;
            part.holds_inside(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t))
        })
    })
}

/// [`segment_enters`] of a point.
pub fn point_enters(parts: &[LegPart], p: Vec3) -> bool {
    parts.iter().any(|part| part.holds_inside(p))
}

/// [`segment_enters`] of a triangle.
pub fn triangle_enters(parts: &[LegPart], corners: &[Vec3; 3]) -> bool {
    parts.iter().any(|part| {
        part.of_triangle(corners, LEAST_SHARE).is_some_and(|piece| {
            let n = piece.len() as f64;
            let w: [f64; 3] =
                std::array::from_fn(|k| piece.iter().map(|corner| corner[k]).sum::<f64>() / n);
            part.holds_inside(std::array::from_fn(|i| {
                w[0] * corners[0][i] + w[1] * corners[1][i] + w[2] * corners[2][i]
            }))
        })
    })
}

impl AlignedCut {
    /// Past the plane at the bend after leg `k`, towards the later leg.
    fn past(&self, k: usize) -> Side {
        let (leg, next) = (&self.legs[k], &self.legs[k + 1]);
        Side::beyond(next.start, add(leg.along, next.along))
    }

    /// Between the planes at leg `k`'s bends.
    fn between(&self, k: usize) -> LegPart {
        let mut sides = Vec::new();
        if k > 0 {
            sides.push(self.past(k - 1));
        }
        if k + 1 < self.legs.len() {
            sides.push(self.past(k).flipped());
        }
        LegPart { sides }
    }

    /// In front of leg `k`'s plane.
    fn before(&self, k: usize) -> Side {
        Side::beyond(self.legs[k].start, self.legs[k].normal)
    }

    /// Whether anything lies in a part: looked at in the legs' plane, as
    /// all its sides run along the axis.
    fn holds(&self, part: &LegPart) -> bool {
        let (o, u) = (self.legs[0].start, self.legs[0].along);
        let v = cross(self.axis, u);
        let at = |x: f64, y: f64| add(o, add(scale(u, x * REACH), scale(v, y * REACH)));
        let round = [at(-3.0, -1.5), at(3.0, -1.5), at(0.0, 3.0)];
        part.of_triangle(&round, LEAST_PART).is_some()
    }

    /// `parts` without what lies in `theirs`, in convex parts.
    fn without(&self, parts: Vec<LegPart>, theirs: &[Side]) -> Vec<LegPart> {
        let mut out = Vec::new();
        for part in parts {
            let shared = theirs.iter().fold(part.clone(), |all, s| all.on(*s));
            if !self.holds(&shared) {
                out.push(part);
                continue;
            }
            let mut rest = part;
            for side in theirs {
                let outside = rest.on(side.flipped());
                if self.holds(&outside) {
                    out.push(outside);
                }
                rest = rest.on(*side);
            }
        }
        out
    }

    /// What between leg `k`'s bends is shown by another leg, whose plane
    /// is nearer, each piece by its sides, as the kernel tells it: legs
    /// that meet share nothing, and on one line the first leg shows it.
    fn shown_by_others(&self, k: usize) -> Vec<Vec<Side>> {
        let mut out = Vec::new();
        let own = self.before(k);
        for j in (0..self.legs.len()).filter(|j| j + 1 < k || *j > k + 1) {
            let other = self.before(j);
            // |other| below |own|: other² - own² = less · more below 0.
            let (less, more) = (other.plus(own.flipped()), other.plus(own));
            let nothing = |s: &Side| dot(s.n, s.n).sqrt() < 1e-9 && s.c.abs() < ON_PLANE;
            let sides = self.between(j).sides;
            if nothing(&less) || nothing(&more) {
                if j < k {
                    out.push(sides);
                }
                continue;
            }
            for pair in [[less.flipped(), more], [less, more.flipped()]] {
                let mut theirs = sides.clone();
                theirs.extend(pair);
                out.push(theirs);
            }
        }
        out
    }

    /// What leg `k` shows: with `cut` what its plane leaves, else on both
    /// sides of it; no farther than `depth` behind it. Before its line's
    /// own start and past its own end nothing is cut.
    fn parts(&self, k: usize, cut: bool, depth: Option<f64>) -> Vec<LegPart> {
        let leg = &self.legs[k];
        let between = self.between(k);
        let along = Side::beyond(leg.start, leg.along);
        let before = self.before(k);
        let mut parts = Vec::new();
        let mut own = between.clone();
        if k == 0 && leg.from.is_finite() {
            parts.push(between.on(along.flipped().moved(leg.from)));
            own = own.on(along.moved(-leg.from));
        }
        if k + 1 == self.legs.len() && leg.to.is_finite() {
            parts.push(between.on(along.moved(-leg.to)));
            own = own.on(along.flipped().moved(leg.to));
        }
        parts.push(behind(own, before, cut, depth));
        for theirs in self.shown_by_others(k) {
            parts = self.without(parts, &theirs);
        }
        parts
    }

    /// What turns leg `k` about its bends into the first leg's plane, where
    /// the view draws it: about the bend before it into the line of the leg
    /// before, then as that one.
    pub fn turn(&self, k: usize) -> Transform {
        let mut turn = Transform::IDENTITY;
        for pair in self.legs.windows(2).take(k) {
            let (before, leg) = (&pair[0], &pair[1]);
            let angle = dot(cross(leg.normal, before.normal), self.axis)
                .atan2(dot(leg.normal, before.normal));
            if let Some(about) = Transform::rotation(leg.start, self.axis, angle) {
                turn = turn.after(&about);
            }
        }
        turn
    }
}

/// `part` behind a leg's plane (`before` is in front of it) with `cut`, and
/// within the section's `depth`.
fn behind(mut part: LegPart, before: Side, cut: bool, depth: Option<f64>) -> LegPart {
    if cut {
        part = part.on(before.flipped());
    }
    if let Some(depth) = depth {
        part = part.on(before.moved(depth));
    }
    part
}

/// What the legs of an offset section show, or the plane of a straight one:
/// each within its stretch along `along` what lies behind its own plane
/// ([`behind`]), and all that lies past the line's ends.
fn offset_parts(
    plane: &CutPlane,
    along: Vec3,
    legs: &[OffsetLeg],
    cut: bool,
    depth: Option<f64>,
) -> Vec<LegPart> {
    let along = Side::beyond(plane.origin, along);
    let before = Side::beyond(plane.origin, plane.normal);
    let mut parts = Vec::new();
    if let Some(from) = legs.first().map(|l| l.from).filter(|v| v.is_finite()) {
        parts.push(LegPart {
            sides: vec![along.flipped().moved(from)],
        });
    }
    for OffsetLeg {
        depth: ahead,
        from,
        to,
    } in legs
    {
        let mut own = LegPart { sides: Vec::new() };
        if from.is_finite() {
            own = own.on(along.moved(-from));
        }
        if to.is_finite() {
            own = own.on(along.flipped().moved(*to));
        }
        parts.push(behind(own, before.moved(-ahead), cut, depth));
    }
    if let Some(to) = legs.last().map(|l| l.to).filter(|v| v.is_finite()) {
        parts.push(LegPart {
            sides: vec![along.moved(-to)],
        });
    }
    parts
}

impl ViewSpec {
    /// The legs of an angled section, which the view draws each turned into
    /// the first's plane.
    fn aligned(&self) -> Option<&AlignedCut> {
        match (&self.section, &self.section_path) {
            (Some(_), Some(CutPath::Aligned(cut))) if !cut.legs.is_empty() => Some(cut),
            _ => None,
        }
    }

    /// In how many places the view draws what it shows: an angled
    /// section's legs, each turned about its bends; one for any other view.
    pub fn turned_legs(&self) -> usize {
        self.aligned().map_or(1, |cut| cut.legs.len())
    }

    /// What takes a model point that leg `leg` of an angled section shows
    /// to where the view draws it; where it lies, for its first leg and any
    /// other view.
    pub fn leg_turn(&self, leg: usize) -> Transform {
        self.aligned()
            .filter(|_| leg > 0)
            .map_or(Transform::IDENTITY, |cut| cut.turn(leg))
    }

    /// The leg of an angled section that shows a model point
    /// ([`AlignedCut::leg_of`]); 0 for any other view.
    pub fn leg_showing(&self, p: Vec3) -> usize {
        self.aligned().map_or(0, |cut| cut.leg_of(p))
    }

    /// The parts of the model's space the leg `leg` of an angled section
    /// shows, or all the legs of an offset one (whose view draws them where
    /// they lie): with `cut` what the leg's plane leaves of it, else also
    /// what lies in front of its plane; never what lies beyond the
    /// section's depth. A straight section's one leg is its plane, within
    /// its bound (mitcad#7007). All of the space for a view without a
    /// section.
    pub fn leg_parts(&self, leg: usize, cut: bool) -> Vec<LegPart> {
        self.leg_parts_within(leg, cut, self.section_depth())
    }

    /// [`Self::leg_parts`] with this depth in place of the section's own.
    fn leg_parts_within(&self, leg: usize, cut: bool, depth: Option<f64>) -> Vec<LegPart> {
        let Some(plane) = &self.section else {
            return vec![LegPart { sides: Vec::new() }];
        };
        match &self.section_path {
            None => {
                // One leg, across the whole view unless it is limited to
                // its line.
                let (along, from, to) = plane
                    .bound
                    .map_or((plane.normal, f64::NEG_INFINITY, f64::INFINITY), |b| {
                        (b.along, b.from, b.to)
                    });
                let only = OffsetLeg {
                    depth: 0.0,
                    from,
                    to,
                };
                offset_parts(plane, along, &[only], cut, depth)
            }
            Some(CutPath::Aligned(aligned)) if leg < aligned.legs.len() => {
                aligned.parts(leg, cut, depth)
            }
            Some(CutPath::Aligned(_)) => Vec::new(),
            Some(CutPath::Offset { along, legs }) => offset_parts(plane, *along, legs, cut, depth),
        }
    }

    /// The parts of the model's space the section's planes leave, however
    /// far behind them: a body it leaves whole (`uncut`) is drawn unless
    /// nothing of it lies within them ([`segment_enters`],
    /// [`triangle_enters`]), as the kernel tells it (mitcad#3228).
    pub fn left_parts(&self) -> Vec<LegPart> {
        (0..self.turned_legs())
            .flat_map(|leg| self.leg_parts_within(leg, true, None))
            .collect()
    }

    /// What a section shows of a body it leaves whole (`uncut`), which the
    /// view draws where it lies: all but what lies beyond the section's
    /// depth behind the leg that shows it.
    pub fn whole_parts(&self) -> Vec<LegPart> {
        if self.section_depth().is_none() {
            return vec![LegPart { sides: Vec::new() }];
        }
        (0..self.turned_legs())
            .flat_map(|leg| self.leg_parts(leg, false))
            .collect()
    }

    /// How far a model point lies in front of the section's plane, of the
    /// leg that shows it for a line of more than one; None without a
    /// section, and past the ends of one limited to its line, where nothing
    /// is cut.
    pub fn ahead_of_cut(&self, p: Vec3) -> Option<f64> {
        let plane = self.section.as_ref()?;
        let before = Side::beyond(plane.origin, plane.normal).at(p);
        let inside = |u: f64, from: f64, to: f64| u > from + ON_PLANE && u < to - ON_PLANE;
        match &self.section_path {
            None => plane
                .bound
                .is_none_or(|b| inside(Side::beyond(plane.origin, b.along).at(p), b.from, b.to))
                .then_some(before),
            Some(CutPath::Offset { along, legs }) => {
                let u = Side::beyond(plane.origin, *along).at(p);
                let (first, last) = (legs.first()?, legs.last()?);
                if !inside(u, first.from, last.to) {
                    return None;
                }
                // On a jog what either leg leaves is left.
                legs.iter()
                    .filter(|l| u >= l.from - ON_PLANE && u <= l.to + ON_PLANE)
                    .map(|l| before - l.depth)
                    .min_by(f64::total_cmp)
            }
            Some(CutPath::Aligned(cut)) => {
                let k = cut.leg_of(p);
                let leg = cut.legs.get(k)?;
                let u = Side::beyond(leg.start, leg.along).at(p);
                let from = if k == 0 { leg.from } else { f64::NEG_INFINITY };
                let to = if k + 1 == cut.legs.len() {
                    leg.to
                } else {
                    f64::INFINITY
                };
                inside(u, from, to).then(|| cut.before(k).at(p))
            }
        }
    }

    /// Whether the section takes a model point away: it lies in front of
    /// the plane of the leg that shows it.
    pub fn taken(&self, p: Vec3) -> bool {
        self.ahead_of_cut(p).is_some_and(|ahead| ahead > ON_PLANE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing_view::{AlignedLeg, CutBound};

    fn near(a: Vec3, b: Vec3) -> bool {
        distance(a, b) < 1e-9
    }

    /// A section cut from the plan (seen from +Z) through these points of
    /// the XY plane; it takes what lies to the right of its line, and its
    /// view looks at the first leg's cut.
    fn section(points: &[[f64; 2]], open: bool, depth: Option<f64>) -> ViewSpec {
        let n = points.len() - 1;
        let legs: Vec<AlignedLeg> = points
            .windows(2)
            .enumerate()
            .map(|(k, w)| {
                let d = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
                let l = d[0].hypot(d[1]);
                let along = [d[0] / l, d[1] / l, 0.0];
                AlignedLeg {
                    start: [w[0][0], w[0][1], 0.0],
                    along,
                    normal: [along[1], -along[0], 0.0],
                    from: if open && k == 0 {
                        f64::NEG_INFINITY
                    } else {
                        0.0
                    },
                    to: if open && k + 1 == n { f64::INFINITY } else { l },
                }
            })
            .collect();
        let path = CutPath::Aligned(AlignedCut {
            axis: [0.0, 0.0, 1.0],
            legs: legs.clone(),
        });
        spec(legs[0].start, legs[0].normal, path, depth)
    }

    fn spec(origin: Vec3, normal: Vec3, path: CutPath, depth: Option<f64>) -> ViewSpec {
        ViewSpec {
            toward_eye: normal,
            x_axis: cross([0.0, 0.0, 1.0], normal),
            hidden: false,
            smooth: false,
            exact: true,
            quick: true,
            section: Some(CutPlane {
                origin,
                normal,
                bound: None,
                cross_section: false,
                depth,
            }),
            deflection: 0.01,
            scale: None,
            uncut: Vec::new(),
            local: Vec::new(),
            section_path: Some(path),
        }
    }

    /// Two legs along x at y 0 and, from x 10 on, at y 15 (the view looks
    /// along +y).
    fn offset(from: f64, to: f64) -> ViewSpec {
        let legs = vec![
            OffsetLeg {
                depth: 0.0,
                from,
                to: 10.0,
            },
            OffsetLeg {
                depth: -15.0,
                from: 10.0,
                to,
            },
        ];
        let along = [1.0, 0.0, 0.0];
        spec(
            [0.0; 3],
            [0.0, -1.0, 0.0],
            CutPath::Offset { along, legs },
            None,
        )
    }

    /// The area of a triangle's pieces, in parts of the triangle's.
    fn share(pieces: &[Weights]) -> f64 {
        pieces
            .iter()
            .map(|p| {
                (0..p.len())
                    .map(|i| {
                        let (a, b) = (p[i], p[(i + 1) % p.len()]);
                        a[1] * b[2] - b[1] * a[2]
                    })
                    .sum::<f64>()
            })
            .sum()
    }

    /// Every leg of three bends is drawn on the first one's line, one after
    /// the other, at its own length.
    #[test]
    fn every_leg_is_turned_onto_the_first_ones_line() {
        let spec = section(
            &[
                [0.0, 0.0],
                [10.0, 0.0],
                [20.0, 10.0],
                [30.0, 10.0],
                [30.0, 40.0],
            ],
            false,
            None,
        );
        assert_eq!(spec.turned_legs(), 4);
        let bend = 10.0 + 200f64.sqrt();
        for (leg, from, to) in [
            (1, [20.0, 10.0, 7.0], [bend, 0.0, 7.0]),
            (2, [30.0, 10.0, 0.0], [bend + 10.0, 0.0, 0.0]),
            (3, [30.0, 40.0, -2.0], [bend + 40.0, 0.0, -2.0]),
            // 5 behind the last leg's plane, 5 behind the first's.
            (3, [25.0, 20.0, 0.0], [bend + 20.0, 5.0, 0.0]),
        ] {
            let drawn = spec.leg_turn(leg).apply_point(from);
            assert!(near(drawn, to), "leg {leg}: {drawn:?} {to:?}");
        }
        assert!(near(
            spec.leg_turn(0).apply_point([3.0, 4.0, 5.0]),
            [3.0, 4.0, 5.0]
        ));
    }

    /// An offset section takes away what lies in front of the leg that
    /// shows it, not of the first one's plane.
    #[test]
    fn an_offset_leg_takes_away_what_lies_in_front_of_it() {
        let spec = offset(f64::NEG_INFINITY, f64::INFINITY);
        assert!(!spec.taken([5.0, 5.0, 0.0]));
        assert!(spec.taken([15.0, 5.0, 0.0]));
        assert!(spec.taken([5.0, -1.0, 0.0]));
        assert!(!spec.taken([15.0, 15.0, 0.0]));
        // On the jog the first leg leaves it.
        assert!(!spec.taken([10.0, 5.0, 0.0]));
        let parts = spec.leg_parts(0, true);
        let pieces = segment_pieces(&parts, [0.0, 5.0, 0.0], [40.0, 5.0, 0.0]);
        assert_eq!(pieces, vec![(0.0, 0.25)]);
        assert!(segment_pieces(&parts, [12.0, 5.0, 0.0], [40.0, 5.0, 0.0]).is_empty());
        // Limited to its line, nothing is taken past its ends.
        let limited = offset(0.0, 20.0);
        assert!(limited.taken([15.0, 5.0, 0.0]));
        assert!(!limited.taken([25.0, 5.0, 0.0]) && !limited.taken([-5.0, -5.0, 0.0]));
        let pieces = segment_pieces(
            &limited.leg_parts(0, true),
            [0.0, 5.0, 0.0],
            [40.0, 5.0, 0.0],
        );
        assert_eq!(pieces, vec![(0.0, 0.25), (0.5, 1.0)]);
    }

    /// A triangle across an offset section's jog is cut where the jog and
    /// the deeper leg cut it.
    #[test]
    fn a_triangle_is_cut_to_what_the_legs_show() {
        let spec = offset(f64::NEG_INFINITY, f64::INFINITY);
        let parts = spec.leg_parts(0, true);
        // Half the square from (0, 0) to (20, 20): the first leg keeps x
        // below 10, 150 of its 200; the second y above 15, nothing of it.
        let low = [[0.0; 3], [20.0, 0.0, 0.0], [0.0, 20.0, 0.0]];
        assert!((share(&triangle_pieces(&parts, &low)) - 0.75).abs() < 1e-9);
        // The other half: 50 of it left of the jog, and of what lies right
        // of it the 50 above y 15.
        let high = [[20.0, 0.0, 0.0], [20.0, 20.0, 0.0], [0.0, 20.0, 0.0]];
        assert!((share(&triangle_pieces(&parts, &high)) - 0.5).abs() < 1e-9);
        let front = [[12.0, 0.0, 0.0], [20.0, 0.0, 0.0], [20.0, 14.0, 0.0]];
        assert!(triangle_pieces(&parts, &front).is_empty());
    }

    /// Along x and up from a bend at (10, 0): the first leg shows what lies
    /// before the plane halving the angle, the second what lies past it,
    /// each what is behind its own plane.
    #[test]
    fn an_angled_leg_shows_its_side_of_the_bend() {
        let spec = section(&[[0.0, 0.0], [10.0, 0.0], [10.0, 30.0]], true, None);
        let (first, second) = (spec.leg_parts(0, true), spec.leg_parts(1, true));
        let contains = |parts: &[LegPart], p: Vec3| parts.iter().any(|part| part.contains(p));
        assert!(contains(&first, [2.0, 5.0, 0.0]) && !contains(&second, [2.0, 5.0, 0.0]));
        assert!(contains(&second, [8.0, 20.0, 0.0]) && !contains(&first, [8.0, 20.0, 0.0]));
        // In front of the second leg's plane, though behind the first's.
        assert!(spec.taken([12.0, 20.0, 0.0]));
        assert!(!contains(&first, [12.0, 20.0, 0.0]) && !contains(&second, [12.0, 20.0, 0.0]));
        // Along y 5 the bend's plane is at x 5.
        let (a, b) = ([0.0, 5.0, 0.0], [20.0, 5.0, 0.0]);
        assert_eq!(segment_pieces(&first, a, b), vec![(0.0, 0.25)]);
        assert_eq!(segment_pieces(&second, a, b), vec![(0.25, 0.5)]);
        // An edge on the bend's own axis is on both.
        let axis = ([10.0, 0.0, 0.0], [10.0, 0.0, 9.0]);
        for parts in [&first, &second] {
            assert_eq!(segment_pieces(parts, axis.0, axis.1), vec![(0.0, 1.0)]);
        }
        assert_eq!(spec.leg_showing(axis.1), 0);
    }

    /// The depth is measured behind each leg, of a body left whole too,
    /// whose part in front of the legs stays.
    #[test]
    fn the_depth_ends_what_each_leg_shows() {
        let spec = section(&[[0.0, 0.0], [10.0, 0.0], [10.0, 30.0]], true, Some(3.0));
        let (a, b) = ([0.0, 20.0, 0.0], [20.0, 20.0, 0.0]);
        let second = spec.leg_parts(1, true);
        let pieces = segment_pieces(&second, a, b);
        assert_eq!(pieces.len(), 1);
        assert!((pieces[0].0 - 0.35).abs() < 1e-9 && (pieces[0].1 - 0.5).abs() < 1e-9);
        let whole = segment_pieces(&spec.whole_parts(), a, b);
        assert_eq!(whole.len(), 1);
        assert!((whole[0].0 - 0.35).abs() < 1e-9 && (whole[0].1 - 1.0).abs() < 1e-9);
    }

    /// A straight section across the whole view, or limited to 0 to 20
    /// along x, that takes what lies at y below 0.
    fn straight(limited: bool, depth: Option<f64>) -> ViewSpec {
        let along = [1.0, 0.0, 0.0];
        let path = CutPath::Offset {
            along,
            legs: Vec::new(),
        };
        let mut spec = spec([0.0; 3], [0.0, -1.0, 0.0], path, depth);
        spec.section_path = None;
        if let Some(plane) = spec.section.as_mut().filter(|_| limited) {
            plane.bound = Some(CutBound {
                along,
                from: 0.0,
                to: 20.0,
            });
        }
        spec
    }

    /// A straight section's plane is its one leg (mitcad#7007): of a body it
    /// cuts what lies behind it, or past the ends of a limited one, and of
    /// one it leaves whole all of it, up to the depth.
    #[test]
    fn a_straight_section_shows_a_whole_body_on_both_sides() {
        let (a, b) = ([5.0, -10.0, 0.0], [5.0, 30.0, 0.0]);
        let past = ([25.0, -10.0, 0.0], [25.0, 30.0, 0.0]);
        for limited in [false, true] {
            let spec = straight(limited, None);
            assert_eq!(
                segment_pieces(&spec.leg_parts(0, true), a, b),
                vec![(0.25, 1.0)]
            );
            assert_eq!(segment_pieces(&spec.whole_parts(), a, b), vec![(0.0, 1.0)]);
            let deep = straight(limited, Some(20.0));
            assert_eq!(segment_pieces(&deep.whole_parts(), a, b), vec![(0.0, 0.75)]);
            // Past a limited one's end nothing is cut, however far.
            let end = if limited { 1.0 } else { 0.75 };
            let pieces = segment_pieces(&deep.whole_parts(), past.0, past.1);
            assert_eq!(pieces, vec![(0.0, end)]);
        }
    }

    /// A triangle is cut at a straight section's plane, at its depth and at
    /// the ends of a limited one's line, and whole where it crosses none of
    /// them, only touches one, or crosses an end where nothing is taken on
    /// either side (mitcad#7142).
    #[test]
    fn a_straight_section_cuts_a_triangle_at_its_plane_and_its_depth() {
        let pieces = |spec: &ViewSpec, corners| triangle_pieces(&spec.leg_parts(0, true), &corners);
        // Half of a square from x 5 to 15 and y -10 to 30.
        let across = [[5.0, -10.0, 0.0], [15.0, -10.0, 0.0], [15.0, 30.0, 0.0]];
        for limited in [false, true] {
            // Behind the plane, its upper 30 of 40.
            let plane = straight(limited, None);
            assert!((share(&pieces(&plane, across)) - 0.5625).abs() < 1e-9);
            // Up to y 10 of that: without the upper 20 of 40.
            let deep = straight(limited, Some(10.0));
            assert!((share(&pieces(&deep, across)) - 0.3125).abs() < 1e-9);
        }
        // One end past a limited line's end, where nothing is taken.
        let beside = [[10.0, -10.0, 0.0], [30.0, -10.0, 0.0], [30.0, -5.0, 0.0]];
        assert!(pieces(&straight(false, None), beside).is_empty());
        assert!((share(&pieces(&straight(true, None), beside)) - 0.75).abs() < 1e-9);
        // On both sides of that end, but behind the plane; on the plane but
        // for a rounding; and between the plane and the depth.
        for whole in [
            [[10.0, 5.0, 0.0], [30.0, 5.0, 0.0], [30.0, 9.0, 0.0]],
            [[5.0, -1e-9, 0.0], [15.0, 1e-9, 0.0], [15.0, 9.0, 0.0]],
            [[5.0, 0.0, 0.0], [15.0, 0.0, 0.0], [15.0, 10.0, 0.0]],
        ] {
            assert_eq!(
                pieces(&straight(true, Some(10.0)), whole),
                vec![WHOLE.to_vec()]
            );
        }
    }

    /// What a section leaves something of: not what only touches its plane
    /// or, in front of it, the end of its line, and however far behind it.
    #[test]
    fn what_only_touches_the_plane_is_not_left() {
        for limited in [false, true] {
            let left = straight(limited, Some(20.0)).left_parts();
            assert!(!segment_enters(&left, [5.0, -9.0, 0.0], [5.0, 0.0, 0.0]));
            assert!(!segment_enters(&left, [5.0, 0.0, 0.0], [9.0, 0.0, 0.0]));
            assert!(segment_enters(&left, [5.0, -9.0, 0.0], [5.0, 1.0, 0.0]));
            assert!(segment_enters(&left, [5.0, 50.0, 0.0], [9.0, 50.0, 0.0]));
            assert!(!point_enters(&left, [5.0, 0.0, 0.0]) && point_enters(&left, [5.0, 1.0, 0.0]));
            let front = [[5.0, -9.0, 0.0], [9.0, -9.0, 0.0], [5.0, 0.0, 0.0]];
            let on = [[5.0, 0.0, 0.0], [9.0, 0.0, 0.0], [5.0, 0.0, 9.0]];
            let across = [[5.0, -9.0, 0.0], [9.0, -9.0, 0.0], [5.0, 1.0, 0.0]];
            assert!(!triangle_enters(&left, &front) && !triangle_enters(&left, &on));
            assert!(triangle_enters(&left, &across));
            // Up to the end of a limited line, and past it.
            assert!(!segment_enters(&left, [20.0, -9.0, 0.0], [20.0, -1.0, 0.0]));
            assert!(!segment_enters(&left, [9.0, -9.0, 0.0], [20.0, -9.0, 0.0]));
            let past = segment_enters(&left, [9.0, -9.0, 0.0], [21.0, -9.0, 0.0]);
            assert_eq!(past, limited);
        }
    }

    /// A line folded back beside itself: what lies between its first and
    /// its last leg is shown by the nearer one, once, and all of it by some
    /// leg.
    #[test]
    fn a_folded_line_shows_each_point_once() {
        let spec = section(
            &[[-20.0, 0.0], [10.0, 0.0], [10.0, 10.0], [-20.0, 10.0]],
            false,
            None,
        );
        let legs: Vec<Vec<LegPart>> = (0..3).map(|k| spec.leg_parts(k, true)).collect();
        for x in [-15.5, -7.25, 1.5, 7.75, 9.6] {
            for y in [0.5, 3.25, 6.5, 9.25] {
                let p = [x, y, 0.0];
                let shown: Vec<usize> = (0..3)
                    .filter(|k| legs[*k].iter().any(|part| part.contains(p)))
                    .collect();
                assert_eq!(shown, vec![spec.leg_showing(p)], "{p:?}");
            }
        }
        // Across the fold, half of it on each.
        let (a, b) = ([-10.0, 0.0, 0.0], [-10.0, 10.0, 0.0]);
        for (k, want) in [(0, (0.0, 0.5)), (2, (0.5, 1.0))] {
            let pieces = segment_pieces(&legs[k], a, b);
            assert_eq!(pieces.len(), 1, "{k}: {pieces:?}");
            assert!((pieces[0].0 - want.0).abs() < 1e-9 && (pieces[0].1 - want.1).abs() < 1e-9);
        }
    }
}
