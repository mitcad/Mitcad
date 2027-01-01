// SPDX-License-Identifier: MIT
//! One run of a curve feature's curve in several runs apart (mitcad#8128,
//! GitHub mitcad/Mitcad#2153): a plane lengthwise through a tube gives two
//! lines, and a Blend Curve's end or a Curve on Face's held end is at an
//! end of either. The reference ([`CurveRunRef`]) stands beside the end's
//! `{"feature"}` and keeps where every open run started and ended when the
//! run was picked, since nothing names a run: two runs may come from the
//! same face and the same plane, and their order changes with their places
//! (`intersection_curve::ranked`).
//!
//! At each recompute the run is found again ([`CurveRunRef::end_on`]) by
//! these rules, and lost, for the feature to say so, when none tells it:
//!
//! 1. an end now lies where the picked one was;
//! 2. all the runs moved by one shift: the run at the picked one's place in
//!    them;
//! 3. there are as many open runs as before, and each run then has another
//!    one now as its nearest: the picked one's.
//!
//! A run's free ends are the ends of its pieces that no other piece of it
//! meets, so a joint inside a run is never one; a closed run has none.

use serde::{Deserialize, Serialize};

use super::blend_curve::CurveEnd;
use super::intersection_curve::{CurveChain, runs};
use crate::datum::Vec3;
use crate::kernel::Curve3;
use crate::sweeps::PathCurve;
use mitcad_model_base::curves::{curve_ends, join_tolerance};
use mitcad_vec3::{add, distance, scale, sub};

/// Which run of a curve feature's curve an end is on: `{"picked": 1,
/// "ends": [[[x, y, z], [x, y, z]], …]}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CurveRunRef {
    /// The run's place in `ends`, from 0.
    pub picked: usize,
    /// Where each open run of the curve started and ended when the run was
    /// picked, in the coordinates of the curve feature's component.
    pub ends: Vec<[Vec3; 2]>,
}

/// An open run: its two free ends, each the piece it is on, whether it is
/// that piece's end, and its place.
struct OpenRun<'a> {
    at: [(&'a Curve3, bool); 2],
    points: [Vec3; 2],
}

/// The free ends of a run's pieces; none for a closed run or one that
/// branches.
fn open_run<'a>(run: &[&'a PathCurve], tolerance: f64) -> Option<OpenRun<'a>> {
    let ends: Vec<(&'a Curve3, bool, Vec3)> = run
        .iter()
        .filter_map(|piece| curve_ends(&piece.curve).map(|(a, b)| (&piece.curve, a, b)))
        .flat_map(|(curve, a, b)| [(curve, false, a), (curve, true, b)])
        .collect();
    let mut free = ends.iter().enumerate().filter(|(i, end)| {
        ends.iter()
            .enumerate()
            .all(|(j, other)| *i == j || distance(end.2, other.2) > tolerance)
    });
    let (Some((_, first)), Some((_, last)), None) = (free.next(), free.next(), free.next()) else {
        return None;
    };
    Some(OpenRun {
        at: [(first.0, first.1), (last.0, last.1)],
        points: [first.2, last.2],
    })
}

/// What a click on a curve feature's curve takes.
#[derive(Debug, Clone, PartialEq)]
pub enum RunAt {
    /// The curve is in one run: the whole curve.
    Whole,
    /// The run clicked is closed or branches: it has no two free ends.
    NoEnds,
    /// The run clicked.
    Run(CurveRunRef),
}

/// The run of a curve nearest to `at`, the first of several as near.
pub(crate) fn run_at(curve: &[PathCurve], at: Vec3) -> RunAt {
    let runs = runs(curve);
    if runs.len() < 2 {
        return RunAt::Whole;
    }
    let tolerance = join_tolerance(curve);
    let mut nearest: Option<(f64, usize)> = None;
    for (i, run) in runs.iter().enumerate() {
        let pieces: Vec<PathCurve> = run.iter().map(|piece| (*piece).clone()).collect();
        let far = CurveChain::new(&pieces).map_or(f64::INFINITY, |chain| {
            distance(chain.at(chain.nearest(at)).0, at)
        });
        if nearest.is_none_or(|(least, _)| far < least) {
            nearest = Some((far, i));
        }
    }
    let mut picked = None;
    let mut ends = Vec::new();
    for (i, run) in runs.iter().enumerate() {
        let Some(open) = open_run(run, tolerance) else {
            continue;
        };
        if nearest.is_some_and(|(_, run)| run == i) {
            picked = Some(ends.len());
        }
        ends.push(open.points);
    }
    match picked {
        Some(picked) => RunAt::Run(CurveRunRef { picked, ends }),
        None => RunAt::NoEnds,
    }
}

/// The middle of the ends of all runs.
fn middle(ends: &[[Vec3; 2]]) -> Vec3 {
    let sum = ends.iter().flatten().fold([0.0; 3], |sum, p| add(sum, *p));
    scale(sum, 0.5 / ends.len().max(1) as f64)
}

impl CurveRunRef {
    /// A run among those kept, at finite places.
    pub(crate) fn check(&self) -> Result<(), String> {
        if self.picked >= self.ends.len() {
            return Err(format!(
                "the run picked is number {} from 0, but the ends of {} are given",
                self.picked,
                self.ends.len()
            ));
        }
        if self.ends.iter().flatten().flatten().any(|v| !v.is_finite()) {
            return Err("the ends of a curve's runs must be finite".to_owned());
        }
        Ok(())
    }

    /// Its places, for what turns or moves the coordinates they are in.
    pub(crate) fn points_mut(&mut self) -> impl Iterator<Item = &mut Vec3> {
        self.ends.iter_mut().flatten()
    }

    /// The picked run's start or end on the curve as it is now: the piece it
    /// is on, and whether it is that piece's end. None when the run cannot be
    /// told any more.
    pub(crate) fn end_on<'a>(
        &self,
        end: CurveEnd,
        curve: &'a [PathCurve],
    ) -> Option<(&'a Curve3, bool)> {
        let tolerance = join_tolerance(curve);
        let open: Vec<OpenRun<'a>> = runs(curve)
            .iter()
            .filter_map(|run| open_run(run, tolerance))
            .collect();
        let now: Vec<[Vec3; 2]> = open.iter().map(|run| run.points).collect();
        let (run, side) = self.find(usize::from(end == CurveEnd::End), &now, tolerance)?;
        Some(open[run].at[side])
    }

    /// The place in `now` of the picked run's end `side` (0 its start): the
    /// run and which of its ends.
    fn find(&self, side: usize, now: &[[Vec3; 2]], tolerance: f64) -> Option<(usize, usize)> {
        let at = self.ends.get(self.picked)?[side];
        let same = now.iter().enumerate().find_map(|(run, ends)| {
            let side = ends.iter().position(|p| distance(*p, at) <= tolerance)?;
            Some((run, side))
        });
        let turned = |(run, turned): (usize, bool)| (run, if turned { 1 - side } else { side });
        let shifted = self.shifted(now, tolerance).map(turned);
        match (same, shifted) {
            // Another run came to lie exactly where the picked one was.
            (Some(same), Some(shifted)) if same != shifted => None,
            (Some(found), _) | (None, Some(found)) => Some(found),
            (None, None) => self.nearest(now, tolerance).map(turned),
        }
    }

    /// The picked run when all runs moved by one shift, and whether it is
    /// run the other way now.
    fn shifted(&self, now: &[[Vec3; 2]], tolerance: f64) -> Option<(usize, bool)> {
        if now.len() != self.ends.len() {
            return None;
        }
        let shift = sub(middle(now), middle(&self.ends));
        let mut picked = None;
        for (i, ends) in self.ends.iter().enumerate() {
            let [a, b] = ends.map(|p| add(p, shift));
            let near = |p: Vec3, q: Vec3| distance(p, q) <= tolerance;
            let found = now.iter().enumerate().find_map(|(run, [c, d])| {
                if near(a, *c) && near(b, *d) {
                    Some((run, false))
                } else if near(a, *d) && near(b, *c) {
                    Some((run, true))
                } else {
                    None
                }
            })?;
            if i == self.picked {
                picked = Some(found);
            }
        }
        picked
    }

    /// The picked run when each run has its own nearest one now, and whether
    /// it is run the other way: near by how far both ends are, no two as
    /// near.
    fn nearest(&self, now: &[[Vec3; 2]], tolerance: f64) -> Option<(usize, bool)> {
        if now.len() != self.ends.len() {
            return None;
        }
        let mut taken = vec![false; now.len()];
        let mut picked = None;
        for (i, [a, b]) in self.ends.iter().enumerate() {
            let mut far: Vec<(f64, usize, bool)> = now
                .iter()
                .enumerate()
                .flat_map(|(run, [c, d])| {
                    [
                        (distance(*a, *c) + distance(*b, *d), run, false),
                        (distance(*a, *d) + distance(*b, *c), run, true),
                    ]
                })
                .collect();
            far.sort_by(|x, y| x.0.total_cmp(&y.0));
            let (least, run, turned) = *far.first()?;
            if far.get(1).is_some_and(|next| next.0 - least <= tolerance)
                || std::mem::replace(&mut taken[run], true)
            {
                return None;
            }
            if i == self.picked {
                picked = Some((run, turned));
            }
        }
        picked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A run along X at `y`, from `a` to `b`.
    fn along(y: f64, a: f64, b: f64) -> [Vec3; 2] {
        [[a, y, 0.0], [b, y, 0.0]]
    }

    /// The second of three runs at y 0, 10 and 30, x 0 to 50, looked for by
    /// its end.
    fn found(now: &[[Vec3; 2]]) -> Option<(usize, usize)> {
        CurveRunRef {
            picked: 1,
            ends: vec![
                along(0.0, 0.0, 50.0),
                along(10.0, 0.0, 50.0),
                along(30.0, 0.0, 50.0),
            ],
        }
        .find(1, now, 1e-6)
    }

    #[test]
    fn a_run_is_found_where_it_can_be_told_and_lost_where_not() {
        let (a, b, c) = (
            along(0.0, 0.0, 50.0),
            along(10.0, 0.0, 50.0),
            along(30.0, 0.0, 50.0),
        );
        // Unchanged, in another order, run the other way, with fewer or more
        // runs beside it, and cut off at its other end.
        assert_eq!(found(&[a, b, c]), Some((1, 1)));
        assert_eq!(found(&[c, a, along(10.0, 50.0, 0.0)]), Some((2, 0)));
        assert_eq!(found(&[b]), Some((0, 1)));
        assert_eq!(found(&[a, along(5.0, 0.0, 50.0), b, c]), Some((2, 1)));
        assert_eq!(found(&[a, along(10.0, 20.0, 50.0), c]), Some((1, 1)));
        // All of them shifted, farther than they are apart.
        assert_eq!(
            found(&[
                along(25.0, 7.0, 57.0),
                along(35.0, 7.0, 57.0),
                along(55.0, 7.0, 57.0)
            ]),
            Some((1, 1))
        );
        // Longer, and spread apart, in another order.
        assert_eq!(
            found(&[
                along(33.0, 0.0, 80.0),
                along(12.0, 0.0, 80.0),
                along(1.0, 0.0, 80.0)
            ]),
            Some((1, 1))
        );
        // Gone: only the others are left, as they were or moved a little.
        assert_eq!(found(&[a, c]), None);
        assert_eq!(
            found(&[along(1.0, 0.0, 50.0), along(31.0, 0.0, 50.0)]),
            None
        );
        assert_eq!(found(&[]), None);
        // As near to two.
        assert_eq!(
            found(&[a, along(8.0, 0.0, 50.0), along(12.0, 0.0, 50.0)]),
            None
        );
        // Shifted by just their distance: another run is where it was.
        let two = CurveRunRef {
            picked: 1,
            ends: vec![a, b],
        };
        assert_eq!(two.find(1, &[b, along(20.0, 0.0, 50.0)], 1e-6), None);
    }
}
