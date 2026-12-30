// SPDX-License-Identifier: MIT
//! Arcs for the short lines of the finished path: fewer lines in the
//! program, and round where the part is.

use super::{P2, P3, dist2, xy};
use crate::CamError;
use crate::stop;
use crate::toolpath::{Move, arc_sweep};

/// The fewest lines an arc stands for.
const LEAST: usize = 3;

/// The largest radius (mm): a flatter arc is as good as a line.
const LARGEST: f64 = 1000.0;

/// How far apart an arc is looked at (mm).
const SEEN: f64 = 0.1;

/// An arc about `center`, turning by `sweep`.
struct Arc {
    center: P2,
    sweep: f64,
}

/// `moves` with an arc for lines one after the other at one feed, none
/// faster than `cutting`, wherever one passes within half the `tolerance`
/// of all their ends, bulges past none of them by more than all of it, goes
/// down as evenly as they do, and is `free` all along. Refused at a Cancel.
pub(super) fn with_arcs(
    moves: Vec<Move>,
    cutting: f64,
    tolerance: f64,
    free: impl Fn(P3) -> bool,
) -> Result<Vec<Move>, CamError> {
    let mut out = Vec::with_capacity(moves.len());
    let mut points: Vec<P3> = Vec::new();
    let mut k = 0;
    while k < moves.len() {
        let Move::Line { feed, .. } = moves[k] else {
            out.push(moves[k]);
            k += 1;
            continue;
        };
        // The lines at one feed from here on, with the place before them.
        points.clear();
        points.extend(out.last().map(Move::to));
        let first = points.len();
        while let Some(&Move::Line { to, feed: f }) = moves.get(k)
            && f == feed
        {
            points.push(to);
            k += 1;
        }
        let mut i = 0;
        if first == 0 {
            out.push(Move::Line {
                to: points[0],
                feed,
            });
        }
        while i + 1 < points.len() {
            stop::check()?;
            if feed <= cutting
                && let Some((j, arc)) = longest(&points, i, tolerance, &free)
            {
                out.push(Move::Arc {
                    to: points[j],
                    center: arc.center,
                    ccw: arc.sweep > 0.0,
                    feed,
                });
                i = j;
            } else {
                i += 1;
                out.push(Move::Line {
                    to: points[i],
                    feed,
                });
            }
        }
    }
    Ok(out)
}

/// The arc from point `i` that reaches farthest, and to which point.
fn longest(
    points: &[P3],
    i: usize,
    tolerance: f64,
    free: &impl Fn(P3) -> bool,
) -> Option<(usize, Arc)> {
    let last = points.len() - 1;
    let fits = |j: usize| fitted(&points[i..=j], tolerance);
    let mut good = i + LEAST;
    if good > last {
        return None;
    }
    let mut best = fits(good)?;
    // In longer and longer steps, then back in halves.
    let mut step = 1;
    let mut bad = last + 1;
    while good < last {
        let j = (good + step).min(bad - 1);
        if j == good {
            break;
        }
        if let Some(arc) = fits(j) {
            (good, best) = (j, arc);
            step = if bad > last { 2 * step } else { step };
        } else {
            bad = j;
            step = ((bad - good) / 2).max(1);
        }
    }
    let (a, b) = (points[i], points[good]);
    let radius = dist2(xy(a), best.center);
    let start = (a[1] - best.center[1]).atan2(a[0] - best.center[0]);
    // By the way itself: a steep one goes far down in little across.
    let long = (radius * best.sweep).hypot(b[2] - a[2]);
    let n = (long / SEEN).ceil().max(1.0);
    let clear = (1..n as usize).all(|k| {
        let t = k as f64 / n;
        let (sin, cos) = (start + best.sweep * t).sin_cos();
        free([
            best.center[0] + radius * cos,
            best.center[1] + radius * sin,
            a[2] + (b[2] - a[2]) * t,
        ])
    });
    clear.then_some((good, best))
}

/// The arc from the first of `points` to the last that passes nearest to
/// those between, when it stands for them.
fn fitted(points: &[P3], tolerance: f64) -> Option<Arc> {
    let (first, last) = (points[0], points[points.len() - 1]);
    let (a, b) = (xy(first), xy(last));
    let chord = dist2(a, b);
    if chord < 1e-6 {
        return None;
    }
    // Its center is on the line square to the chord through its middle.
    let middle = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let square = [-(b[1] - a[1]) / chord, (b[0] - a[0]) / chord];
    let (mut above, mut below) = (0.0, 0.0);
    for p in &points[1..points.len() - 1] {
        let q = [p[0] - middle[0], p[1] - middle[1]];
        let off = q[0] * square[0] + q[1] * square[1];
        above += (q[0] * q[0] + q[1] * q[1] - chord * chord / 4.0) * off;
        below += off * off;
    }
    if below < 1e-18 {
        return None;
    }
    let far = above / below / 2.0;
    let center = [middle[0] + square[0] * far, middle[1] + square[1] * far];
    let radius = far.hypot(chord / 2.0);
    if radius > LARGEST {
        return None;
    }
    // The way round is that of the point farthest off the chord.
    let p = xy(points[points.len() / 2]);
    let ccw = (p[0] - middle[0]) * square[0] + (p[1] - middle[1]) * square[1] < 0.0;
    let sweep = arc_sweep(a, b, center, ccw);
    if sweep.abs() > std::f64::consts::PI {
        return None;
    }
    let mut before = 0.0;
    for w in points.windows(2) {
        let (p, q) = (xy(w[0]), xy(w[1]));
        let half = dist2(p, q) / 2.0;
        if half >= radius || radius - (radius * radius - half * half).sqrt() > tolerance {
            return None;
        }
        if half < 1e-9 {
            // Straight down: no arc does that.
            return None;
        }
        // In order along it, and each at its height.
        let on = if q == b {
            sweep.abs()
        } else {
            arc_sweep(a, q, center, ccw).abs()
        };
        let height = first[2] + (last[2] - first[2]) * on / sweep.abs();
        if on <= before
            || on > sweep.abs() + 1e-12
            || (dist2(q, center) - radius).abs() > tolerance / 2.0
            || (w[1][2] - height).abs() > tolerance / 2.0
        {
            return None;
        }
        before = on;
    }
    Some(Arc { center, sweep })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(points: &[P3]) -> Vec<Move> {
        let mut out = vec![Move::Rapid { to: points[0] }];
        out.extend(points[1..].iter().map(|&to| Move::Line { to, feed: 500.0 }));
        out
    }

    fn round(from: f64, to: f64, n: usize, down: f64) -> Vec<P3> {
        (0..=n)
            .map(|k| {
                let t = k as f64 / n as f64;
                let (sin, cos) = (from + (to - from) * t).to_radians().sin_cos();
                [20.0 * cos, 20.0 * sin, -down * t]
            })
            .collect()
    }

    #[test]
    fn a_round_wall_is_cut_in_arcs() {
        // All the way round and down, both ways round.
        for to in [360.0, -360.0] {
            let arcs = with_arcs(lines(&round(0.0, to, 200, 0.5)), 500.0, 0.01, |_| true).unwrap();
            assert!((3..=5).contains(&arcs.len()), "{arcs:?}");
            for m in &arcs[1..] {
                let Move::Arc { center, ccw, .. } = m else {
                    panic!("{m:?}");
                };
                assert!(dist2(*center, [0.0, 0.0]) < 1e-6);
                assert_eq!(*ccw, to > 0.0);
            }
        }
    }

    /// What stands beside a steep way down is not passed over between two
    /// looks at it.
    #[test]
    fn a_steep_arc_is_looked_at_all_the_way_down() {
        // 7 mm round and 70 mm down.
        let steep = lines(&round(0.0, 20.0, 40, 70.0));
        let seen = std::cell::RefCell::new(vec![steep[0].to()]);
        let arcs = with_arcs(steep, 500.0, 0.01, |p| {
            seen.borrow_mut().push(p);
            true
        })
        .unwrap();
        assert_eq!(arcs.len(), 2, "{arcs:?}");
        let seen = seen.into_inner();
        let apart = |w: &[P3]| crate::toolpath::dist3(w[0], w[1]);
        assert!(seen.windows(2).all(|w| apart(w) <= SEEN + 1e-9));
        assert!(seen[seen.len() - 1][2] < -69.8);
    }

    #[test]
    fn corners_and_uneven_heights_stay_lines() {
        let square = [[0.0, 0.0], [9.0, 0.0], [9.0, 9.0], [0.0, 9.0], [0.0, 1.0]];
        let square = lines(&square.map(|[x, y]| [x, y, -1.0]));
        let arcs = |moves: &[Move], free| with_arcs(moves.to_vec(), 500.0, 0.01, |_| free).unwrap();
        assert_eq!(arcs(&square, true), square);
        let mut bumpy = round(0.0, 90.0, 60, 0.0);
        bumpy.iter_mut().step_by(2).for_each(|p| p[2] += 0.1);
        let bumpy = lines(&bumpy);
        assert_eq!(arcs(&bumpy, true), bumpy);
        // Nor where the tool must not go.
        let wall = lines(&round(0.0, 90.0, 60, 0.0));
        assert_eq!(arcs(&wall, false), wall);
        // Nor any more once canceled.
        let _stop = stop::stop_when(Some(std::sync::Arc::new(|| true)));
        assert!(with_arcs(wall, 500.0, 0.01, |_| true).is_err());
    }
}
