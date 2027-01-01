// SPDX-License-Identifier: MIT
//! A fillet's sections on curved faces, reaching beyond them (mitcad#7449,
//! mitcad#8210). A straight step along a curved face lies beside it, so
//! what is laid on the faces is never lofted as it is: a bead's section
//! reaches a little into the parts (`wedge`, [`WedgeCorner::bead`]), a
//! tool's a little out of the part it cuts ([`WedgeCorner::bevel`],
//! [`WedgeCorner::slot`]), and the booleans leave the parts' own faces.
//!
//! With a bevel height below the leg, or a gap, the bead lies on faces that
//! its own preparation makes: the first part is cut by the tools first, and
//! then the bead by that part.

use mitcad_vec3::{add, cross, distance, dot, norm, scale, sub, unit};

use super::contour::{LEAST_RISE, arc_over};
use super::{LEG_PIECES, Legs, OnFace, STEP, V3, WEDGE_LEAST, WedgeCorner};

/// A direction in the plane square to the unit `t`: how `n` lies there and
/// how much of it. None when it stands along `t`.
pub(super) fn flat(t: V3, n: V3) -> Option<(V3, f64)> {
    let m = sub(n, scale(t, dot(n, t)));
    let part = norm(m);
    (part > 0.1).then(|| (scale(m, 1.0 / part), part))
}

/// The point `by` mm under a face at `at`, in the plane square to `t`.
pub(super) fn into(t: V3, (p, n): &OnFace, by: f64) -> Option<V3> {
    flat(t, *n).map(|(m, part)| sub(*p, scale(m, by / part)))
}

/// How a face bends from one point to the next: positive where it bends away
/// from the bead.
fn bend(a: &OnFace, b: &OnFace) -> f64 {
    dot(sub(b.1, a.1), sub(b.0, a.0))
}

/// The most a face bows over a straight step towards the bead: the steps'
/// sagitta.
pub(super) fn bow(from: OnFace, leg: &[OnFace]) -> f64 {
    let mut last = from;
    let mut most = 0.0_f64;
    for at in leg {
        most = most.max(-bend(&last, at) / 8.0);
        last = *at;
    }
    most
}

/// A line that goes on beyond a point on a face: straight on along `dir`, or
/// round the circle it is on (its center and radius).
#[derive(Clone, Copy)]
pub(super) struct Onward {
    pub(super) dir: V3,
    pub(super) round: Option<(V3, f64)>,
}

/// From the point `toe` on a face on along `line` until that is `by` under
/// the face, less where the face or the line bends away before; None where
/// that is less than a part of `depth`. `before` is the leg's point before the
/// toe.
pub(super) fn beyond(
    before: &OnFace,
    toe: &OnFace,
    line: Onward,
    by: f64,
    depth: f64,
) -> Option<V3> {
    let sine = -dot(line.dir, toe.1);
    let step = distance(toe.0, before.0);
    let mut curvature = bend(before, toe) / (step * step);
    if let Some((center, radius)) = line.round {
        curvature += dot(sub(center, toe.0), toe.1) / (radius * radius);
    }
    let by = if curvature > 0.0 {
        by.min(0.9 * sine * sine / (2.0 * curvature))
    } else {
        by
    };
    (sine > 0.0 && by >= WEDGE_LEAST * depth).then(|| {
        let on = 2.0 * by / (sine + (sine * sine - 2.0 * curvature * by).sqrt());
        match line.round {
            None => add(toe.0, scale(line.dir, on)),
            Some((center, radius)) => {
                let (s, c) = (on / radius).sin_cos();
                add(
                    center,
                    add(scale(sub(toe.0, center), c), scale(line.dir, radius * s)),
                )
            }
        }
    })
}

/// The bead's face between its toes in the plane square to `t`, `rise` mm out
/// of the straight line (less than 0 into the bead, which lies on the side of
/// `root`): how it goes on beyond each toe.
pub(super) struct FaceLine {
    pub(super) at_toe: Onward,
    pub(super) at_top: Onward,
    /// The unit vector from the circle's center to the arc's middle, with the
    /// center and the radius.
    round: Option<(V3, V3, f64)>,
    sign: f64,
}

impl FaceLine {
    pub(super) fn new(toe: V3, top: V3, root: V3, t: V3, rise: f64) -> Option<Self> {
        let along = unit(sub(top, toe))?;
        let straight = |dir| Onward { dir, round: None };
        if rise.abs() <= LEAST_RISE {
            return Some(FaceLine {
                at_toe: straight(scale(along, -1.0)),
                at_top: straight(along),
                round: None,
                sign: 1.0,
            });
        }
        let out = unit(cross(t, along))?;
        let sign = rise.signum();
        let out = if dot(out, sub(toe, root)) < 0.0 {
            scale(out, -sign)
        } else {
            scale(out, sign)
        };
        let (radius, half) = arc_over(distance(toe, top), rise);
        let middle = scale(add(toe, top), 0.5);
        let center = add(middle, scale(out, rise.abs() - radius));
        let (s, c) = half.sin_cos();
        let round = Some((center, radius));
        let way = |along: V3| Onward {
            dir: sub(scale(along, c), scale(out, s)),
            round,
        };
        Some(FaceLine {
            at_toe: way(scale(along, -1.0)),
            at_top: way(along),
            round: Some((out, center, radius)),
            sign,
        })
    }

    /// How far the same face rises out of the line between `a` and `b`, two
    /// points of it.
    pub(super) fn rise(&self, a: V3, b: V3) -> f64 {
        self.round.map_or(0.0, |(out, center, radius)| {
            let middle = scale(add(a, b), 0.5);
            self.sign * (radius - dot(sub(middle, center), out))
        })
    }
}

/// What of a fillet is laid on the faces at a corner, each a leg's points
/// from the joint edge on.
pub(super) struct LaidLegs<'a> {
    /// On the other part, to the first toe.
    pub(super) first: &'a [OnFace],
    /// On the side face, to the top.
    pub(super) second: &'a [OnFace],
    /// On the side face, to the end of the bevel.
    pub(super) bevel: &'a [OnFace],
    /// On the contact face under the first part, to the penetration's end
    /// and to the gap's (none without a gap).
    pub(super) under: &'a [OnFace],
    pub(super) deep: &'a [OnFace],
}

/// The contact face's points as the other part's face under them: the
/// contact face looks into that part.
fn turned(leg: &[OnFace]) -> Vec<OnFace> {
    leg.iter().map(|(p, n)| (*p, scale(*n, -1.0))).collect()
}

impl LaidLegs<'_> {
    /// Where the gap's top meets the bevel and where it ends (the contact
    /// face's points moved the gap's height into the part), the gap `high`;
    /// None where it is higher than the bevel.
    pub(super) fn gap(&self, t: V3, high: f64) -> Option<(V3, V3)> {
        let (far, n) = self.under.last()?;
        let (up, _) = flat(t, scale(*n, -1.0))?;
        let top = self.bevel.last()?.0;
        let part = high / dot(sub(top, *far), up);
        if !(0.0..=1.0 + 1e-9).contains(&part) {
            return None;
        }
        let meets = add(*far, scale(sub(top, *far), part.min(1.0)));
        let (end, n) = self.deep.last()?;
        let (up, _) = flat(t, scale(*n, -1.0))?;
        Some((meets, add(*end, scale(up, high))))
    }

    /// The points on the side face from the top down to above the bevel's
    /// end.
    pub(super) fn above_bevel(&self, legs: Legs) -> impl Iterator<Item = &OnFace> {
        let steps = LEG_PIECES as f64;
        self.second
            .iter()
            .enumerate()
            .take(LEG_PIECES - 1)
            .rev()
            .filter(move |(j, _)| legs.up * (*j as f64 + 1.0) / steps > legs.bevel + 1e-6)
            .map(|(_, at)| at)
    }
}

impl WedgeCorner {
    /// The point `under` mm under the other part's face and `out` mm out of
    /// the first part's side face.
    fn beside(&self, under: f64, out: f64) -> Option<V3> {
        let (m1, part1) = flat(self.t, self.other)?;
        let (m2, part2) = flat(self.t, self.side)?;
        let (r1, r2) = (-under / part1, out / part2);
        let c = dot(m1, m2);
        let det = 1.0 - c * c;
        (det >= 1e-4).then(|| {
            add(
                self.root,
                add(
                    scale(m1, (r1 - c * r2) / det),
                    scale(m2, (r2 - c * r1) / det),
                ),
            )
        })
    }

    /// How deep a section reaches under the other part's face: `depth` and
    /// what that bows.
    fn down(&self, on: &LaidLegs<'_>, depth: f64) -> f64 {
        let root = (self.root, self.other);
        depth
            + bow(root, on.first)
                .max(bow(root, &turned(on.under)))
                .max(bow(root, &turned(on.deep)))
    }

    /// The section of a bead whose bevel ends below its top, or that has a gap,
    /// reaching `depth` mm and more into the parts everywhere but at its face
    /// (`line`): the corner, the first leg, the top, the side face down to the
    /// bevel's end, behind the bevel (and round the gap that it fills), and
    /// back under the first part. With how far its face rises.
    pub(super) fn bead(
        &self,
        on: &LaidLegs<'_>,
        legs: Legs,
        line: &FaceLine,
        depth: f64,
    ) -> Option<(Vec<V3>, f64)> {
        let t = self.t;
        let down = self.down(on, depth);
        let back = depth + bow((self.root, self.side), on.second);
        let [first @ .., before_toe, toe] = on.first else {
            return None;
        };
        let [.., before_top, top] = on.second else {
            return None;
        };
        let mut points = vec![into(t, &(self.root, self.other), down)?];
        for at in first.iter().chain([before_toe]) {
            points.push(into(t, at, down)?);
        }
        let to = beyond(before_toe, toe, line.at_toe, down, depth)?;
        let up_to = beyond(before_top, top, line.at_top, back, depth)?;
        points.push(to);
        points.push(up_to);
        for at in on.above_bevel(legs) {
            points.push(into(t, at, back)?);
        }
        let end = on.bevel.last()?.0;
        let far = on.under.last()?;
        // Behind the bevel: square to it, away from the joint edge.
        let behind = unit(cross(t, sub(end, far.0)))?;
        let behind = if dot(behind, sub(self.root, far.0)) > 0.0 {
            scale(behind, -1.0)
        } else {
            behind
        };
        let (up, _) = flat(t, self.other)?;
        let away = unit(sub(far.0, self.root))?;
        if legs.bevelled() {
            points.push(add(end, scale(behind, depth)));
        }
        let under = turned(on.under);
        if legs.slotted() && legs.fill {
            let (meets, gap_end) = on.gap(t, legs.slot)?;
            let deep = turned(on.deep);
            // (The contact face's bow over the whole gap.)
            let steps = (LEG_PIECES * LEG_PIECES) as f64;
            let over = depth + steps * bow((self.root, scale(self.other, -1.0)), on.deep);
            points.push(add(meets, add(scale(behind, depth), scale(up, over))));
            points.push(add(gap_end, add(scale(away, depth), scale(up, over))));
            points.push(add(into(t, deep.last()?, down)?, scale(away, depth)));
            for at in deep[..deep.len() - 1].iter().rev() {
                points.push(into(t, at, down)?);
            }
        } else {
            points.push(add(far.0, scale(behind, depth)));
            points.push(add(into(t, under.last()?, down)?, scale(away, depth)));
            for at in under[..under.len() - 1].iter().rev() {
                points.push(into(t, at, down)?);
            }
        }
        Some((points, line.rise(to, up_to)))
    }

    /// The section of the tool that cuts the bevel out of the first part: the
    /// bevel, going on beyond both its ends, and round the corner outside the
    /// part.
    pub(super) fn bevel(&self, on: &LaidLegs<'_>, depth: f64) -> Option<Vec<V3>> {
        let t = self.t;
        let down = self.down(on, depth);
        let side = turned(on.bevel);
        let out = depth + bow((self.root, scale(self.side, -1.0)), &side);
        let under = turned(on.under);
        let [near @ .., before_far, far] = under.as_slice() else {
            return None;
        };
        let [low @ .., before_end, end] = side.as_slice() else {
            return None;
        };
        let way = unit(sub(end.0, far.0))?;
        let straight = |dir| Onward { dir, round: None };
        let mut points = vec![beyond(
            before_far,
            far,
            straight(scale(way, -1.0)),
            down,
            depth,
        )?];
        points.push(into(t, before_far, down)?);
        for at in near.iter().rev() {
            points.push(into(t, at, down)?);
        }
        points.push(self.beside(down, out)?);
        for at in low.iter().chain([before_end]) {
            points.push(into(t, at, out)?);
        }
        points.push(beyond(before_end, end, straight(way), out, depth)?);
        Some(points)
    }

    /// The section of the tool that cuts the gap out of the first part: from
    /// outside the part under it to the gap's end, square there, and back at
    /// the gap's height along the contact face.
    pub(super) fn slot(
        &self,
        on: &LaidLegs<'_>,
        (d1, d2): (V3, V3),
        high: f64,
        depth: f64,
    ) -> Option<Vec<V3>> {
        let t = self.t;
        // (Deeper than the bevel's tool, so that no two faces of them lie on
        // each other.)
        let down = 2.0 * self.down(on, depth);
        let (up, _) = flat(t, self.other)?;
        let rises = dot(d2, up);
        if rises <= 1e-6 {
            return None;
        }
        let side = add(self.root, scale(d2, high / rises));
        let out = STEP + 0.1 * high + depth;
        let leans = dot(sub(side, self.root), d1).max(0.0);
        let mut points = vec![add(self.root, sub(scale(d1, leans + out), scale(up, down)))];
        let deep = turned(on.deep);
        for at in &deep {
            points.push(into(t, at, down)?);
        }
        for at in deep.iter().rev() {
            points.push(into(t, at, -high * flat(t, at.1)?.1)?);
        }
        points.push(add(side, scale(d1, out)));
        Some(points)
    }
}
