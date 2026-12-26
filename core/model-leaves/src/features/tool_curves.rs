// SPDX-License-Identifier: MIT
//! Open sketch curves of a split's or a trim's tool lengthened at their
//! free ends by Extend Splitting Tool (Extend Trimming Tool; GitHub
//! mitcad/Mitcad#1558, mitcad#4509), so that a line beside a body cuts the
//! body where the line carried on would.
//!
//! An open chain that does not reach across the bodies is continued at its
//! free ends along its end tangents: a line along its direction, an arc
//! (of a circle or an ellipse) along its curve, at most to the full curve,
//! a spline by a straight piece along its end tangent. Each such end goes
//! on until the curve's sweep passes the bodies' box (grown a little) on
//! that side. Which ends:
//! - a free end inside the bodies' outline seen along the sweep direction
//!   (the line through it along the direction meets a body);
//! - with both free ends outside the outline, both ends when the chain's
//!   sweep misses the bodies; a chain whose sweep meets them already
//!   crosses and is left as drawn (an open chain cutting a corner off).
//!
//! An end where the chain meets another chain is not free. Closed chains,
//! helices and points stay as they are, and so does a chain the kernel
//! cannot measure. The pieces keep their curves' names, so the faces they
//! sweep keep theirs (`<feature>:side(<curve>)`).
//!
//! Curves that bound regions of their sketch cut as the regions' edges;
//! [`edges_stop_inside`] tells a body split where such edges end inside a
//! body and the curves themselves go on (mitcad#6282).

use mitcad_model_base::curves::{bspline_point, conic_point, curve_ends, join_tolerance_of};
use mitcad_vec3::{add, dot, norm, scale, sub, unit};

use crate::kernel::{BoundingBox, Curve3};
use crate::sweeps::PathCurve;

const TAU: f64 = std::f64::consts::TAU;
/// The angle an arc is continued by between two looks at where it is.
const ARC_STEP: f64 = TAU / 360.0;
/// How much shorter than its full curve an arc that is part of a longer
/// chain stays, so that it does not run into its own chain.
const ARC_GAP: f64 = TAU / 360.0;

/// What the extension asks about the bodies; `None` when it cannot be told
/// (the chain then stays as drawn).
pub trait Reach {
    /// Whether the line through `point` along the sweep direction meets a
    /// body.
    fn line_meets(&mut self, point: [f64; 3]) -> Option<bool>;
    /// Whether the chain swept along the direction meets a body.
    fn sweep_meets(&mut self, chain: &[PathCurve]) -> Option<bool>;
}

/// The chains with the open ones that do not cross the bodies inside
/// `bounds` (their box) lengthened at their free ends, as the module says;
/// `direction` is the unit sweep direction. The chains come in order with
/// their pieces running head to tail ([`super::path::wall_chains`]).
pub fn extended_chains(
    chains: Vec<Vec<PathCurve>>,
    direction: [f64; 3],
    bounds: &BoundingBox,
    reach: &mut impl Reach,
) -> Vec<Vec<PathCurve>> {
    let all_ends: Vec<Option<([f64; 3], [f64; 3])>> =
        chains.iter().map(|c| chain_ends(c)).collect();
    let tolerance = join_tolerance_of(all_ends.iter().flatten().flat_map(|(a, b)| [*a, *b]));
    // An end no other chain end meets.
    let free = |p: [f64; 3]| {
        all_ends
            .iter()
            .flatten()
            .flat_map(|(a, b)| [*a, *b])
            .filter(|q| mitcad_vec3::distance(*q, p) <= tolerance)
            .count()
            == 1
    };
    let bodies = Outline::new(bounds, direction, 0.0);
    let grown = Outline::grown(bounds, direction);
    let mut result = Vec::with_capacity(chains.len());
    for (chain, ends) in chains.into_iter().zip(&all_ends) {
        let Some((start, end)) = *ends else {
            result.push(chain);
            continue;
        };
        if mitcad_vec3::distance(start, end) <= tolerance {
            result.push(chain);
            continue;
        }
        let free_ends = [start, end].map(free);
        if !free_ends.iter().any(|f| *f) {
            result.push(chain);
            continue;
        }
        // A free end inside the outline: the line through it meets a body
        // (never one outside the outline of the bodies' box).
        let mut inside = [false; 2];
        let mut known = true;
        for (k, p) in [start, end].into_iter().enumerate() {
            if !free_ends[k] || !bodies.contains(p) {
                continue;
            }
            match reach.line_meets(p) {
                Some(meets) => inside[k] = meets,
                None => known = false,
            }
        }
        if !known {
            result.push(chain);
            continue;
        }
        let lengthen = if inside.iter().any(|i| *i) {
            inside
        } else {
            match reach.sweep_meets(&chain) {
                Some(false) => free_ends,
                _ => [false; 2],
            }
        };
        result.push(lengthened(chain, lengthen, &grown));
    }
    result
}

/// How far (mm) past the end of an edge [`edges_stop_inside`] looks: more
/// than where a body's own edge can lie beside a curve drawn on it.
const PAST_END: f64 = 1e-3;

/// Whether the edges of a sketch's regions on a split's chosen curves (each
/// as points along it, in 3D) stop inside a body although their curves go
/// on (mitcad#6282): a free end (one no other of the edges meets) past which
/// the line along the sweep direction still meets a body. `curves` are the
/// chosen curves; an end that is the curve's own end goes on only with
/// `extend`. False as well where the reach cannot be told.
#[doc(hidden)]
pub fn edges_stop_inside(
    edges: &[Vec<[f64; 3]>],
    curves: &[PathCurve],
    extend: bool,
    reach: &mut impl Reach,
) -> bool {
    let ends: Vec<[f64; 3]> = edges
        .iter()
        .filter_map(|e| Some([*e.first()?, *e.last()?]))
        .flatten()
        .collect();
    let own: Vec<[f64; 3]> = curves
        .iter()
        .filter_map(|c| curve_ends(&c.curve))
        .flat_map(|(a, b)| [a, b])
        .collect();
    let tolerance = join_tolerance_of(ends.iter().copied());
    let met = |all: &[[f64; 3]], p: [f64; 3]| {
        all.iter()
            .filter(|q| mitcad_vec3::distance(**q, p) <= tolerance)
            .count()
    };
    edges.iter().any(|edge| {
        let [first, second, ..] = edge[..] else {
            return false;
        };
        let [.., before, last] = edge[..] else {
            return false;
        };
        [(first, second), (last, before)]
            .into_iter()
            .any(|(end, inner)| {
                // Its own end is one of `ends`.
                if met(&ends, end) != 1 || (!extend && met(&own, end) > 0) {
                    return false;
                }
                unit(sub(end, inner)).is_some_and(|out| {
                    reach.line_meets(add(end, scale(out, PAST_END))) == Some(true)
                })
            })
    })
}

/// The start and the end of an open chain; None for a closed curve.
fn chain_ends(chain: &[PathCurve]) -> Option<([f64; 3], [f64; 3])> {
    let (start, _) = curve_ends(&chain.first()?.curve)?;
    let (_, end) = curve_ends(&chain.last()?.curve)?;
    Some((start, end))
}

/// A box seen along a direction: which points lie inside its outline.
struct Outline {
    min: [f64; 3],
    max: [f64; 3],
    direction: [f64; 3],
    center: [f64; 3],
    /// Half the box's diagonal: no point of the outline lies farther from
    /// the center's line along the direction.
    radius: f64,
}

impl Outline {
    fn new(bounds: &BoundingBox, direction: [f64; 3], margin: f64) -> Self {
        let min = bounds.min.map(|v| v - margin);
        let max = bounds.max.map(|v| v + margin);
        Self {
            min,
            max,
            direction,
            center: std::array::from_fn(|k| 0.5 * (min[k] + max[k])),
            radius: 0.5 * mitcad_vec3::distance(min, max),
        }
    }

    /// The box grown by 5 % of its diagonal and at least 1 mm on every side,
    /// as the preview of an extended tool reaches past its bodies.
    fn grown(bounds: &BoundingBox, direction: [f64; 3]) -> Self {
        let diagonal = mitcad_vec3::distance(bounds.min, bounds.max);
        Self::new(bounds, direction, (0.05 * diagonal).max(1.0))
    }

    /// Whether the line through `point` along the direction meets the box.
    fn contains(&self, point: [f64; 3]) -> bool {
        let (mut low, mut high) = (f64::NEG_INFINITY, f64::INFINITY);
        for (((p, d), min), max) in point
            .into_iter()
            .zip(self.direction)
            .zip(self.min)
            .zip(self.max)
        {
            if d.abs() < 1e-12 {
                if p < min - 1e-9 || p > max + 1e-9 {
                    return false;
                }
                continue;
            }
            let a = (min - p) / d;
            let b = (max - p) / d;
            low = low.max(a.min(b));
            high = high.min(a.max(b));
        }
        low <= high + 1e-9
    }

    /// The part of `v` at right angles to the direction.
    fn across(&self, v: [f64; 3]) -> [f64; 3] {
        sub(v, scale(self.direction, dot(v, self.direction)))
    }

    /// How far a line from `point` along the unit `tangent` goes until no
    /// later point of it lies inside the outline; zero when the tangent
    /// runs along the direction.
    fn line_reach(&self, point: [f64; 3], tangent: [f64; 3]) -> f64 {
        let across = norm(self.across(tangent));
        if across < 1e-6 {
            return 0.0;
        }
        (norm(self.across(sub(point, self.center))) + self.radius) / across
    }

    /// How far (a parameter, at most `max`) a curve `at(t)` is continued
    /// from `t` in the direction `sign` until it has left the outline after
    /// being inside it; all of `max` when it stays inside, none when it
    /// never comes inside.
    fn arc_reach(&self, at: impl Fn(f64) -> [f64; 3], t: f64, sign: f64, max: f64) -> f64 {
        if max <= 0.0 {
            return 0.0;
        }
        let mut entered = self.contains(at(t));
        let mut done = 0.0;
        while done < max {
            let next = (done + ARC_STEP).min(max);
            if self.contains(at(t + sign * next)) {
                entered = true;
            } else if entered {
                // Where it leaves, between the two looks.
                let (mut inside, mut outside) = (done, next);
                for _ in 0..48 {
                    let middle = 0.5 * (inside + outside);
                    if self.contains(at(t + sign * middle)) {
                        inside = middle;
                    } else {
                        outside = middle;
                    }
                }
                return outside;
            }
            done = next;
        }
        if entered { max } else { 0.0 }
    }
}

/// The chain lengthened at its start (`ends[0]`) and its end (`ends[1]`).
fn lengthened(mut chain: Vec<PathCurve>, ends: [bool; 2], outline: &Outline) -> Vec<PathCurve> {
    let lone = chain.len() == 1;
    // An arc's room to grow: its full curve, less a little in a longer
    // chain; one lone arc grown at both ends shares it.
    let mut room: Option<f64> = None;
    if ends[0] {
        let first = chain.remove(0);
        let (piece, before) = lengthened_piece(first, false, outline, lone, &mut room);
        chain.insert(0, piece);
        if let Some(before) = before {
            chain.insert(0, before);
        }
    }
    if ends[1] {
        let last = chain.pop().expect("a chain has pieces");
        let (piece, after) = lengthened_piece(last, true, outline, lone, &mut room);
        chain.push(piece);
        chain.extend(after);
    }
    chain
}

/// One end piece lengthened at its end (`at_end`) or its start, and a
/// straight piece to add beyond it (a spline's).
fn lengthened_piece(
    piece: PathCurve,
    at_end: bool,
    outline: &Outline,
    lone: bool,
    room: &mut Option<f64>,
) -> (PathCurve, Option<PathCurve>) {
    let name = piece.name.clone();
    let curve = match piece.curve {
        Curve3::Line { start, end } => {
            let Some(tangent) = unit(if at_end {
                sub(end, start)
            } else {
                sub(start, end)
            }) else {
                return (
                    PathCurve {
                        name,
                        curve: Curve3::Line { start, end },
                    },
                    None,
                );
            };
            let from = if at_end { end } else { start };
            let to = add(from, scale(tangent, outline.line_reach(from, tangent)));
            if at_end {
                Curve3::Line { start, end: to }
            } else {
                Curve3::Line { start: to, end }
            }
        }
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            start,
            end,
            closed: false,
        } => {
            let span = (end - start).abs();
            let left = room.get_or_insert(if lone {
                (TAU - span).max(0.0)
            } else {
                (TAU - span - ARC_GAP).max(0.0)
            });
            let at = |t| conic_point(center, normal, x_axis, (major, minor), t);
            let grows = if end >= start { 1.0 } else { -1.0 };
            let (from, sign) = if at_end {
                (end, grows)
            } else {
                (start, -grows)
            };
            let by = outline.arc_reach(at, from, sign, *left);
            *left -= by;
            let (start, end) = if at_end {
                (start, end + sign * by)
            } else {
                (start + sign * by, end)
            };
            // A lone arc grown all round is its full curve.
            let closed = lone && *left <= 1e-12 && (end - start).abs() >= TAU - 1e-9;
            Curve3::Conic {
                center,
                normal,
                x_axis,
                major,
                minor,
                start,
                end: if closed { start + grows * TAU } else { end },
                closed,
            }
        }
        curve @ Curve3::BSpline { .. } => {
            let Some((point, tangent)) = spline_end(&curve, at_end) else {
                return (PathCurve { name, curve }, None);
            };
            let reach = outline.line_reach(point, tangent);
            if reach <= 0.0 {
                return (PathCurve { name, curve }, None);
            }
            let far = add(point, scale(tangent, reach));
            let straight = if at_end {
                Curve3::Line {
                    start: point,
                    end: far,
                }
            } else {
                Curve3::Line {
                    start: far,
                    end: point,
                }
            };
            return (
                PathCurve {
                    name: name.clone(),
                    curve,
                },
                Some(PathCurve {
                    name,
                    curve: straight,
                }),
            );
        }
        other => other,
    };
    (PathCurve { name, curve }, None)
}

/// A spline's end (`at_end`) or start and its unit tangent there pointing
/// out of the curve.
fn spline_end(curve: &Curve3, at_end: bool) -> Option<([f64; 3], [f64; 3])> {
    let Curve3::BSpline {
        degree,
        poles,
        weights,
        knots,
    } = curve
    else {
        return None;
    };
    let p = *degree as usize;
    if p == 0 || poles.len() <= p || knots.len() != poles.len() + p + 1 {
        return None;
    }
    let (first, last) = (knots[p], knots[poles.len()]);
    if last <= first {
        return None;
    }
    let step = (last - first) * 1e-6;
    let at = |t| bspline_point(p, poles, weights, knots, t);
    let (end, inner) = if at_end {
        (at(last), at(last - step))
    } else {
        (at(first), at(first + step))
    };
    Some((end, unit(sub(end, inner))?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bodies in a box, seen by points: a line meets them where it passes
    /// over `meets`' box; a sweep meets them where a point of the chain
    /// does.
    struct Boxed {
        meets: BoundingBox,
        lines: usize,
        sweeps: usize,
    }

    impl Boxed {
        fn new(min: [f64; 3], max: [f64; 3]) -> Self {
            Self {
                meets: BoundingBox { min, max },
                lines: 0,
                sweeps: 0,
            }
        }

        fn over(&self, p: [f64; 3]) -> bool {
            Outline::new(&self.meets, [0.0, 0.0, 1.0], 0.0).contains(p)
        }
    }

    impl Reach for Boxed {
        fn line_meets(&mut self, point: [f64; 3]) -> Option<bool> {
            self.lines += 1;
            Some(self.over(point))
        }

        fn sweep_meets(&mut self, chain: &[PathCurve]) -> Option<bool> {
            self.sweeps += 1;
            Some(chain.iter().any(|piece| {
                let (a, b) = curve_ends(&piece.curve).expect("open");
                (0..=100).any(|i| {
                    let s = f64::from(i) / 100.0;
                    self.over(add(scale(a, 1.0 - s), scale(b, s)))
                })
            }))
        }
    }

    fn line(name: &str, start: [f64; 2], end: [f64; 2]) -> PathCurve {
        PathCurve {
            name: name.to_owned(),
            curve: Curve3::Line {
                start: [start[0], start[1], 0.0],
                end: [end[0], end[1], 0.0],
            },
        }
    }

    const UP: [f64; 3] = [0.0, 0.0, 1.0];

    fn plate() -> BoundingBox {
        BoundingBox {
            min: [0.0, 0.0, 0.0],
            max: [40.0, 20.0, 10.0],
        }
    }

    fn ends_of(chain: &[PathCurve]) -> ([f64; 3], [f64; 3]) {
        chain_ends(chain).expect("open")
    }

    #[test]
    fn a_line_beside_the_body_is_lengthened_both_ways_past_its_box() {
        // A short line beside the plate along x, its sweep missing it: it
        // grows both ways until it passes the grown box on either side (it
        // runs along the plate at y = -10, so it still misses: the split
        // then says that the tool does not divide the body).
        let mut reach = Boxed::new(plate().min, plate().max);
        let chains = extended_chains(
            vec![vec![line("c1", [15.0, -10.0], [25.0, -10.0])]],
            UP,
            &plate(),
            &mut reach,
        );
        assert_eq!(reach.sweeps, 1);
        assert_eq!(reach.lines, 0);
        let (a, b) = ends_of(&chains[0]);
        assert!(a[0] < -2.0 && b[0] > 42.0, "{a:?} {b:?}");
        assert_eq!(a[1], -10.0);
        assert_eq!(chains[0][0].name, "c1");
        // A line beside the plate that points across it grows into it.
        let mut reach = Boxed::new(plate().min, plate().max);
        let chains = extended_chains(
            vec![vec![line("c1", [20.0, -12.0], [20.0, -5.0])]],
            UP,
            &plate(),
            &mut reach,
        );
        let (a, b) = ends_of(&chains[0]);
        assert!(a[1] < -2.0 && b[1] > 22.0, "{a:?} {b:?}");
        assert_eq!((a[0], b[0]), (20.0, 20.0));
    }

    #[test]
    fn a_line_ending_inside_the_outline_grows_at_that_end_only() {
        let mut reach = Boxed::new(plate().min, plate().max);
        let chains = extended_chains(
            vec![vec![line("c1", [20.0, -5.0], [20.0, 10.0])]],
            UP,
            &plate(),
            &mut reach,
        );
        assert_eq!(reach.sweeps, 0);
        assert_eq!(reach.lines, 1);
        let (a, b) = ends_of(&chains[0]);
        assert_eq!(a, [20.0, -5.0, 0.0]);
        assert!(b[1] > 22.0, "{b:?}");
    }

    #[test]
    fn a_chain_across_the_body_stays_as_drawn() {
        // The corner cut of GitHub mitcad/Mitcad#1450: both free ends
        // outside, the sweep through the plate.
        let drawn = vec![vec![
            line("c1", [30.0, -5.0], [30.0, 5.0]),
            line("c4", [30.0, 5.0], [45.0, 5.0]),
        ]];
        let mut reach = Boxed::new(plate().min, plate().max);
        let chains = extended_chains(drawn.clone(), UP, &plate(), &mut reach);
        assert_eq!(chains, drawn);
        assert_eq!(reach.lines, 0);
        assert_eq!(reach.sweeps, 1);
        // A line across: the same.
        let drawn = vec![vec![line("c1", [-5.0, 10.0], [45.0, 10.0])]];
        let chains = extended_chains(drawn.clone(), UP, &plate(), &mut reach);
        assert_eq!(chains, drawn);
    }

    #[test]
    fn ends_where_chains_meet_and_unknown_reach_stay() {
        // Two lines from one point inside the plate (a T is drawn as two
        // chains meeting there): only their other ends are free.
        let drawn = vec![
            vec![line("c1", [10.0, 10.0], [10.0, 15.0])],
            vec![line("c2", [10.0, 10.0], [15.0, 10.0])],
        ];
        let mut reach = Boxed::new(plate().min, plate().max);
        let chains = extended_chains(drawn, UP, &plate(), &mut reach);
        for chain in &chains {
            let (a, b) = ends_of(chain);
            assert_eq!(a, [10.0, 10.0, 0.0]);
            assert!(b[0] > 42.0 || b[1] > 22.0, "{b:?}");
        }
        // A kernel that cannot tell leaves the chain as drawn.
        struct Unknown;
        impl Reach for Unknown {
            fn line_meets(&mut self, _: [f64; 3]) -> Option<bool> {
                None
            }
            fn sweep_meets(&mut self, _: &[PathCurve]) -> Option<bool> {
                None
            }
        }
        for drawn in [
            vec![vec![line("c1", [20.0, -5.0], [20.0, 10.0])]],
            vec![vec![line("c1", [15.0, -10.0], [25.0, -10.0])]],
        ] {
            assert_eq!(
                extended_chains(drawn.clone(), UP, &plate(), &mut Unknown),
                drawn
            );
        }
    }

    fn arc(start: f64, end: f64) -> PathCurve {
        PathCurve {
            name: "c1".to_owned(),
            curve: Curve3::Conic {
                center: [20.0, -20.0, 0.0],
                normal: UP,
                x_axis: [1.0, 0.0, 0.0],
                major: 25.0,
                minor: 25.0,
                start,
                end,
                closed: false,
            },
        }
    }

    #[test]
    fn an_arc_beside_the_body_grows_along_its_circle() {
        // The circle of radius 25 about (20, -20) passes under the plate
        // (y 0..20 between x of about 5 and 35); the arc drawn is its lower
        // part, far from it.
        let mut reach = Boxed::new(plate().min, plate().max);
        let drawn = arc(1.25 * std::f64::consts::PI, 1.75 * std::f64::consts::PI);
        let chains = extended_chains(vec![vec![drawn]], UP, &plate(), &mut reach);
        assert_eq!(chains[0].len(), 1);
        let Curve3::Conic {
            start, end, closed, ..
        } = chains[0][0].curve
        else {
            panic!("an arc");
        };
        assert!(!closed);
        // Both ends went round, through the plate's outline and out of it.
        let at = |t: f64| [20.0 + 25.0 * t.cos(), -20.0 + 25.0 * t.sin(), 0.0];
        let grown = Outline::grown(&plate(), UP);
        assert!(!grown.contains(at(start)) && !grown.contains(at(end)));
        assert!(end - start > std::f64::consts::PI, "{start} {end}");
        assert!(end - start < TAU);
        // It runs over the top of the circle, where the circle passes under
        // the plate.
        let top = 0.5 * std::f64::consts::PI;
        assert!(start < top && top < end, "{start} {end}");
    }

    #[test]
    fn an_arc_inside_the_outline_grows_to_its_full_circle() {
        let bounds = BoundingBox {
            min: [-100.0, -100.0, 0.0],
            max: [100.0, 100.0, 10.0],
        };
        let mut reach = Boxed::new(bounds.min, bounds.max);
        let small = PathCurve {
            name: "c1".to_owned(),
            curve: Curve3::Conic {
                center: [0.0, 0.0, 0.0],
                normal: UP,
                x_axis: [1.0, 0.0, 0.0],
                major: 10.0,
                minor: 10.0,
                start: 0.0,
                end: 1.0,
                closed: false,
            },
        };
        let chains = extended_chains(vec![vec![small]], UP, &bounds, &mut reach);
        let Curve3::Conic {
            start, end, closed, ..
        } = chains[0][0].curve
        else {
            panic!("an arc");
        };
        assert!(closed);
        assert!((end - start - TAU).abs() < 1e-9, "{start} {end}");
    }

    #[test]
    fn a_spline_ending_inside_the_outline_gets_a_straight_piece_along_its_tangent() {
        // A quadratic spline from (20, -5) bending to end at (25, 5) heading
        // +y there.
        let spline = PathCurve {
            name: "c1".to_owned(),
            curve: Curve3::BSpline {
                degree: 2,
                poles: vec![[20.0, -5.0, 0.0], [25.0, -5.0, 0.0], [25.0, 5.0, 0.0]],
                weights: Vec::new(),
                knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            },
        };
        let mut reach = Boxed::new(plate().min, plate().max);
        let chains = extended_chains(vec![vec![spline.clone()]], UP, &plate(), &mut reach);
        assert_eq!(chains[0].len(), 2);
        assert_eq!(chains[0][0], spline);
        assert_eq!(chains[0][1].name, "c1");
        let Curve3::Line { start, end } = chains[0][1].curve else {
            panic!("a line");
        };
        assert!(mitcad_vec3::distance(start, [25.0, 5.0, 0.0]) < 1e-9);
        assert!((end[0] - 25.0).abs() < 1e-3 && end[1] > 22.0, "{end:?}");
    }

    #[test]
    fn edges_that_stop_inside_a_body_are_told() {
        let edge = |from: f64, to: f64| vec![[20.0, from, 0.0], [20.0, to, 0.0]];
        let mut reach = Boxed::new(plate().min, plate().max);
        // A line from y = 2 to 18 in a rectangle from y = 5 to 15: its edge
        // ends inside the plate (y 0 to 20) and the line goes on.
        let drawn = [line("c5", [20.0, 2.0], [20.0, 18.0])];
        assert!(edges_stop_inside(
            &[edge(5.0, 15.0)],
            &drawn,
            false,
            &mut reach
        ));
        // Two edges of it that meet: the outer ends are looked at.
        assert!(edges_stop_inside(
            &[edge(5.0, 9.0), edge(9.0, 15.0)],
            &drawn,
            false,
            &mut reach
        ));
        // The edge is the whole line: it goes on only when extended.
        let whole = [line("c5", [20.0, 5.0], [20.0, 15.0])];
        for extend in [false, true] {
            assert_eq!(
                edges_stop_inside(&[edge(5.0, 15.0)], &whole, extend, &mut reach),
                extend
            );
        }
        // Edges that reach the plate's edges, or past them.
        let long = [line("c5", [20.0, -9.0], [20.0, 29.0])];
        for (from, to) in [(0.0, 20.0), (-5.0, 25.0)] {
            assert!(!edges_stop_inside(
                &[edge(from, to)],
                &long,
                true,
                &mut reach
            ));
        }
        // A closed loop has no free end.
        let corners = [[5.0, 5.0], [15.0, 5.0], [15.0, 15.0], [5.0, 15.0]];
        let square: Vec<Vec<[f64; 3]>> = (0..4)
            .map(|k| {
                let (a, b) = (corners[k], corners[(k + 1) % 4]);
                vec![[a[0], a[1], 0.0], [b[0], b[1], 0.0]]
            })
            .collect();
        assert!(!edges_stop_inside(&square, &[], true, &mut reach));
    }

    #[test]
    fn a_closed_chain_stays() {
        let square = vec![vec![
            line("c1", [5.0, 5.0], [15.0, 5.0]),
            line("c2", [15.0, 5.0], [15.0, 15.0]),
            line("c3", [15.0, 15.0], [5.0, 15.0]),
            line("c4", [5.0, 15.0], [5.0, 5.0]),
        ]];
        let mut reach = Boxed::new(plate().min, plate().max);
        assert_eq!(
            extended_chains(square.clone(), UP, &plate(), &mut reach),
            square
        );
        assert_eq!(reach.lines + reach.sweeps, 0);
    }
}
