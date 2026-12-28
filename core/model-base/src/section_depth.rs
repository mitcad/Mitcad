// SPDX-License-Identifier: MIT
//! Which leg of an aligned section shows a point, and what lies beyond a
//! section's depth (mitcad#6983): the kernel clips the bodies there, and
//! what the drawing works out itself (picks, threads) asks here, so that
//! both leave out the same; shading and weld beads are cut to the parts of
//! [`crate::section_legs`], which end at the same depth.

use mitcad_vec3::dot;

use crate::datum::Vec3;
use crate::drawing_view::{AlignedCut, CutPath, ViewSpec};

/// How far past the depth, or into a section's stretch from its end, a
/// point counts as there, mm.
const DEPTH_TOLERANCE: f64 = 1e-6;

/// How near the plane at a bend a point counts as on it: both legs reach
/// it, and the first shows it (mitcad#6999).
const ON_BEND: f64 = 1e-9;

/// The shortest piece of a segment told apart, of its length.
const LEAST_PIECE: f64 = 1e-12;

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

impl AlignedCut {
    /// How far a point lies past the plane between leg `k` and the one
    /// after it, towards the later leg.
    fn past_bend(&self, k: usize, p: Vec3) -> f64 {
        let (leg, next) = (&self.legs[k], &self.legs[k + 1]);
        let between = std::array::from_fn(|i| leg.along[i] + next.along[i]);
        dot(sub(p, next.start), between)
    }

    /// How far a point lies in front of leg `k`'s plane, along its normal.
    fn ahead(&self, k: usize, p: Vec3) -> f64 {
        dot(sub(p, self.legs[k].start), self.legs[k].normal)
    }

    /// The leg that shows a point: of the legs between whose bends' planes
    /// it lies, the one whose plane is nearest, the first of those just as
    /// near (at a bend, the leg before it).
    pub fn leg_of(&self, p: Vec3) -> usize {
        let last = self.legs.len().saturating_sub(1);
        let mut best: Option<(usize, f64)> = None;
        for k in 0..=last {
            if (k > 0 && self.past_bend(k - 1, p) < -ON_BEND)
                || (k < last && self.past_bend(k, p) > ON_BEND)
            {
                continue;
            }
            let far = self.ahead(k, p).abs();
            if best.is_none_or(|(_, nearest)| far < nearest - ON_BEND) {
                best = Some((k, far));
            }
        }
        best.map_or(last, |(k, _)| k)
    }
}

impl ViewSpec {
    /// The section's depth, when it has one and shows what lies behind it.
    pub(crate) fn section_depth(&self) -> Option<f64> {
        self.section
            .filter(|plane| !plane.cross_section)
            .and_then(|plane| plane.depth)
    }

    /// Whether a model point lies beyond the section's depth: farther
    /// behind the cut than the section shows, within the stretch it is
    /// limited to. Never without a depth.
    pub fn beyond_depth(&self, p: Vec3) -> bool {
        let (Some(plane), Some(depth)) = (self.section, self.section_depth()) else {
            return false;
        };
        let from_origin = sub(p, plane.origin);
        let beyond = |ahead: f64| ahead < -(depth + DEPTH_TOLERANCE);
        let inside =
            |u: f64, from: f64, to: f64| u > from + DEPTH_TOLERANCE && u < to - DEPTH_TOLERANCE;
        match &self.section_path {
            None => {
                beyond(dot(from_origin, plane.normal))
                    && plane
                        .bound
                        .is_none_or(|b| inside(dot(from_origin, b.along), b.from, b.to))
            }
            Some(CutPath::Offset { along, legs }) => {
                let u = dot(from_origin, *along);
                let (Some(first), Some(last)) = (legs.first(), legs.last()) else {
                    return false;
                };
                let leg = legs.iter().find(|l| u <= l.to).unwrap_or(last);
                inside(u, first.from, last.to) && beyond(dot(from_origin, plane.normal) - leg.depth)
            }
            Some(CutPath::Aligned(cut)) => {
                let k = cut.leg_of(p);
                let Some(leg) = cut.legs.get(k) else {
                    return false;
                };
                // Between its bends a leg shows all that lies between their
                // planes; only the line's own ends limit it.
                let u = dot(sub(p, leg.start), leg.along);
                let from = if k == 0 { leg.from } else { f64::NEG_INFINITY };
                let to = if k + 1 == cut.legs.len() {
                    leg.to
                } else {
                    f64::INFINITY
                };
                inside(u, from, to) && beyond(cut.ahead(k, p))
            }
        }
    }

    /// The pieces of the segment from `a` to `b` (parameters from 0 to 1,
    /// in turn) that lie within the section's depth
    /// ([`Self::beyond_depth`]): the whole of it without a depth, none when
    /// all of it lies beyond.
    pub fn within_depth(&self, a: Vec3, b: Vec3) -> Vec<(f64, f64)> {
        let (Some(plane), Some(depth)) = (self.section, self.section_depth()) else {
            return vec![(0.0, 1.0)];
        };
        // Where the segment can pass from one side to the other: the depth
        // behind each plane, the ends of each stretch, and the planes
        // between an aligned section's legs.
        let mut at = vec![0.0, 1.0];
        let mut crossing = |value: &dyn Fn(Vec3) -> f64| {
            let (v0, v1) = (value(a), value(b));
            if (v0 < 0.0) != (v1 < 0.0) {
                at.push(v0 / (v0 - v1));
            }
        };
        let ahead = |p: Vec3| dot(sub(p, plane.origin), plane.normal);
        match &self.section_path {
            None => {
                crossing(&|p| ahead(p) + depth);
                if let Some(bound) = plane.bound {
                    let u = |p: Vec3| dot(sub(p, plane.origin), bound.along);
                    crossing(&|p| u(p) - bound.from);
                    crossing(&|p| u(p) - bound.to);
                }
            }
            Some(CutPath::Offset { along, legs }) => {
                let u = |p: Vec3| dot(sub(p, plane.origin), *along);
                for leg in legs {
                    crossing(&|p| ahead(p) - leg.depth + depth);
                    for end in [leg.from, leg.to].into_iter().filter(|v| v.is_finite()) {
                        crossing(&|p| u(p) - end);
                    }
                }
            }
            Some(CutPath::Aligned(cut)) => {
                for (k, leg) in cut.legs.iter().enumerate() {
                    crossing(&|p| cut.ahead(k, p) + depth);
                    for end in [leg.from, leg.to].into_iter().filter(|v| v.is_finite()) {
                        crossing(&|p| dot(sub(p, leg.start), leg.along) - end);
                    }
                    if k + 1 < cut.legs.len() {
                        crossing(&|p| cut.past_bend(k, p));
                    }
                    for other in k + 2..cut.legs.len() {
                        crossing(&|p| cut.ahead(k, p) - cut.ahead(other, p));
                        crossing(&|p| cut.ahead(k, p) + cut.ahead(other, p));
                    }
                }
            }
        }
        at.sort_by(f64::total_cmp);
        let mut pieces: Vec<(f64, f64)> = Vec::new();
        for w in at.windows(2) {
            let (from, to) = (w[0], w[1]);
            if to - from <= LEAST_PIECE {
                continue;
            }
            let t = (from + to) / 2.0;
            let middle = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
            if self.beyond_depth(middle) {
                continue;
            }
            match pieces.last_mut() {
                Some(last) if from - last.1 <= LEAST_PIECE => last.1 = to,
                _ => pieces.push((from, to)),
            }
        }
        pieces
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing_view::{AlignedLeg, CutBound, CutPlane, OffsetLeg};

    /// A section seen from -Y (what lies at y below 0 goes) `depth` deep.
    fn section(
        depth: Option<f64>,
        bound: Option<CutBound>,
        section_path: Option<CutPath>,
    ) -> ViewSpec {
        ViewSpec {
            toward_eye: [0.0, -1.0, 0.0],
            x_axis: [1.0, 0.0, 0.0],
            hidden: false,
            smooth: false,
            exact: true,
            quick: true,
            section: Some(CutPlane {
                origin: [0.0; 3],
                normal: [0.0, -1.0, 0.0],
                bound,
                cross_section: false,
                depth,
            }),
            deflection: 0.01,
            scale: None,
            uncut: Vec::new(),
            local: Vec::new(),
            section_path,
        }
    }

    fn same(got: &[(f64, f64)], want: &[(f64, f64)]) -> bool {
        got.len() == want.len()
            && got
                .iter()
                .zip(want)
                .all(|(g, w)| (g.0 - w.0).abs() < 1e-9 && (g.1 - w.1).abs() < 1e-9)
    }

    /// An aligned path of legs through these points of the XY plane, its
    /// normals towards -Y at the first leg, its ends open or not.
    fn aligned(points: &[[f64; 2]], open: bool) -> CutPath {
        let n = points.len() - 1;
        let legs = points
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
        CutPath::Aligned(AlignedCut {
            axis: [0.0, 0.0, 1.0],
            legs,
        })
    }

    /// A straight section 20 deep keeps what lies up to 20 behind it, and
    /// within its bound only; without a depth it keeps everything.
    #[test]
    fn a_straight_section_ends_at_its_depth() {
        let spec = section(Some(20.0), None, None);
        assert!(!spec.beyond_depth([0.0, 20.0, 0.0]));
        assert!(spec.beyond_depth([0.0, 20.1, 0.0]));
        assert!(!spec.beyond_depth([0.0, -50.0, 0.0]));
        let (a, b) = ([0.0, 10.0, 0.0], [0.0, 30.0, 0.0]);
        assert!(same(&spec.within_depth(a, b), &[(0.0, 0.5)]));
        assert!(
            spec.within_depth([0.0, 25.0, 0.0], [9.0, 25.0, 0.0])
                .is_empty()
        );

        let whole = section(None, None, None);
        assert!(!whole.beyond_depth([0.0, 500.0, 0.0]));
        assert!(same(&whole.within_depth(a, b), &[(0.0, 1.0)]));

        let bound = CutBound {
            along: [1.0, 0.0, 0.0],
            from: 0.0,
            to: 10.0,
        };
        let limited = section(Some(20.0), Some(bound), None);
        assert!(limited.beyond_depth([5.0, 25.0, 0.0]));
        assert!(!limited.beyond_depth([15.0, 25.0, 0.0]));
        assert!(same(
            &limited.within_depth([-10.0, 25.0, 0.0], [30.0, 25.0, 0.0]),
            &[(0.0, 0.25), (0.5, 1.0)]
        ));
    }

    /// Each leg of an offset section measures the depth from its own plane.
    #[test]
    fn an_offset_section_measures_its_depth_from_each_leg() {
        let legs = vec![
            OffsetLeg {
                depth: 0.0,
                from: f64::NEG_INFINITY,
                to: 10.0,
            },
            OffsetLeg {
                depth: -15.0,
                from: 10.0,
                to: f64::INFINITY,
            },
        ];
        let along = [1.0, 0.0, 0.0];
        let spec = section(Some(20.0), None, Some(CutPath::Offset { along, legs }));
        assert!(spec.beyond_depth([5.0, 25.0, 0.0]));
        assert!(!spec.beyond_depth([15.0, 25.0, 0.0]));
        assert!(spec.beyond_depth([15.0, 36.0, 0.0]));
        assert!(same(
            &spec.within_depth([0.0, 25.0, 0.0], [20.0, 25.0, 0.0]),
            &[(0.5, 1.0)]
        ));
    }

    /// Each leg of an angled section shows what lies between its bends'
    /// planes, up to the depth behind its own plane.
    #[test]
    fn an_angled_section_measures_its_depth_from_each_leg() {
        // Along x, up at 90 degrees, along x again: bends at (10, 0) and
        // (10, 40); the second leg looks towards -x.
        let path = aligned(&[[0.0, 0.0], [10.0, 0.0], [10.0, 40.0], [30.0, 40.0]], true);
        let CutPath::Aligned(cut) = &path else {
            unreachable!()
        };
        assert_eq!(cut.leg_of([0.0, 5.0, 0.0]), 0);
        assert_eq!(cut.leg_of([5.0, 20.0, 0.0]), 1);
        assert_eq!(cut.leg_of([25.0, 45.0, 0.0]), 2);
        let spec = section(Some(3.0), None, Some(path.clone()));
        assert!(!spec.beyond_depth([0.0, 2.0, 0.0]));
        assert!(spec.beyond_depth([0.0, 4.0, 0.0]));
        assert!(!spec.beyond_depth([8.0, 20.0, 0.0]));
        assert!(spec.beyond_depth([5.0, 20.0, 0.0]));
        assert!(spec.beyond_depth([25.0, 45.0, 0.0]));
        assert!(same(
            &spec.within_depth([0.0, 20.0, 0.0], [10.0, 20.0, 0.0]),
            &[(0.7, 1.0)]
        ));
    }

    /// A line folded back beside itself: between its first and its last
    /// leg each point is shown by the nearer one, and by one only.
    #[test]
    fn a_folded_line_shows_each_point_by_its_nearest_leg() {
        let path = aligned(
            &[[-20.0, 0.0], [10.0, 0.0], [10.0, 10.0], [-20.0, 10.0]],
            false,
        );
        let CutPath::Aligned(cut) = &path else {
            unreachable!()
        };
        assert_eq!(cut.leg_of([-10.0, 2.0, 0.0]), 0);
        assert_eq!(cut.leg_of([-10.0, 8.0, 0.0]), 2);
        assert_eq!(cut.leg_of([9.0, 5.0, 0.0]), 1);
        // On each leg itself, that leg.
        assert_eq!(cut.leg_of([-15.0, 0.0, 0.0]), 0);
        assert_eq!(cut.leg_of([-15.0, 10.0, 0.0]), 2);
    }
}
