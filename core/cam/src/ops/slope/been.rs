// SPDX-License-Identifier: MIT
//! Low ways from cut to cut: how high the tool has to be to go across
//! ground this path has cut before. Of the stock nothing else is known:
//! where the path has not been it, or a clamp, may stand to any height.

use super::{P2, P3, dist2, xy};
use crate::stock::Cutter;
use crate::toolpath::Move;

/// How far over what stands the tool goes across (mm).
pub(super) const SAFE: f64 = 2.0;

/// The most nodes the ground is kept on.
const NODES: f64 = 4e6;

/// What stands at most, by where the path has been. A node speaks for all
/// ground up to half a cell from it: it counts as cut only when all of that
/// is, and is in the tool's way when any of it is.
pub(super) struct Been {
    cutter: Cutter,
    lo: P2,
    step: f64,
    nx: usize,
    ny: usize,
    heights: Vec<f32>,
    /// How far in from the tool's outside the next pass's stock may stand
    /// beside a pass just cut.
    rim: f64,
    /// How many of the path's moves are in it, and where they end.
    seen: usize,
    at: Option<P3>,
}

/// What stands under the tool at a place: the height of its tip over all of
/// it, and over all but the rim.
#[derive(Clone, Copy)]
struct Under {
    all: f64,
    inner: f64,
}

/// A low way across.
pub(super) struct Hop {
    /// The tip's height.
    pub(super) z: f64,
    /// Where it goes, and whether nothing at all can stand in the way
    /// there: else a strip no wider than the next pass may.
    pub(super) way: Vec<(P2, bool)>,
}

impl Been {
    /// Nothing cut yet in the box `[lo, hi]`; the passes `apart`.
    pub(super) fn new(cutter: Cutter, lo: P2, hi: P2, apart: f64) -> Been {
        let r = cutter.radius;
        let step = (r / 12.0).max(((hi[0] - lo[0]) * (hi[1] - lo[1]) / NODES).sqrt());
        let count = |k: usize| ((hi[k] - lo[k]) / step).ceil().max(0.0) as usize + 1;
        let (nx, ny) = (count(0), count(1));
        Been {
            cutter,
            lo,
            step,
            nx,
            ny,
            heights: vec![f32::INFINITY; nx * ny],
            rim: (1.1 * apart + 2.0 * step).min(r / 2.0),
            seen: 0,
            at: None,
        }
    }

    /// How far the ground a node speaks for is from it at most.
    fn half(&self) -> f64 {
        self.step * std::f64::consts::FRAC_1_SQRT_2
    }

    /// Each node within `r` of `p`, with how far it is from there; false
    /// when some of them are off the box.
    fn under(&self, p: P2, r: f64, mut each: impl FnMut(usize, f64)) -> bool {
        let range = |k: usize, n: usize| {
            let (a, b) = (
                ((p[k] - r - self.lo[k]) / self.step).ceil(),
                ((p[k] + r - self.lo[k]) / self.step).floor(),
            );
            let last = n as f64 - 1.0;
            let clipped = a.clamp(0.0, last) as usize..=b.clamp(0.0, last) as usize;
            (clipped, a >= 0.0 && b <= last)
        };
        let ((columns, in_x), (rows, in_y)) = (range(0, self.nx), range(1, self.ny));
        for j in rows {
            let dy = self.lo[1] + j as f64 * self.step - p[1];
            for i in columns.clone() {
                let d = (self.lo[0] + i as f64 * self.step - p[0]).hypot(dy);
                if d <= r {
                    each(j * self.nx + i, d);
                }
            }
        }
        in_x && in_y
    }

    /// Takes in the path as far as it is made.
    pub(super) fn follow(&mut self, moves: &[Move]) {
        for m in &moves[self.seen.min(moves.len())..] {
            let to = m.to();
            // (A rapid goes over it all.)
            if let (Some(from), Move::Line { .. }) = (self.at, m) {
                self.carve(from, to);
            }
            self.at = Some(to);
        }
        self.seen = moves.len();
    }

    fn carve(&mut self, a: P3, b: P3) {
        let pieces = (dist2(xy(a), xy(b)) / (self.cutter.radius / 8.0)).ceil();
        let n = pieces.max(1.0) as usize;
        let half = self.half();
        let mut lower: Vec<(usize, f32)> = Vec::new();
        for k in 1..=n {
            let t = k as f64 / n as f64;
            let p: P3 = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
            lower.clear();
            self.under(xy(p), self.cutter.radius - half, |node, d| {
                lower.push((node, (p[2] + self.cutter.height(d + half)) as f32));
            });
            for &(node, z) in &lower {
                self.heights[node] = self.heights[node].min(z);
            }
        }
    }

    fn at(&self, p: P2) -> Under {
        let (r, half) = (self.cutter.radius, self.half());
        let mut u = Under {
            all: f64::NEG_INFINITY,
            inner: f64::NEG_INFINITY,
        };
        let whole = self.under(p, r + half, |node, d| {
            let z = f64::from(self.heights[node]) - self.cutter.height(d - half);
            u.all = u.all.max(z);
            if d <= r - self.rim {
                u.inner = u.inner.max(z);
            }
        });
        if !whole {
            // Off the box nothing is known.
            u.all = f64::INFINITY;
            u.inner = f64::INFINITY;
        }
        u
    }

    /// The way across from `a` to over `b`, as low as what stands and the
    /// part let it, `rest` the tip's height on the part at a place; not
    /// below `least`. None when that is no lower than `most`.
    pub(super) fn hop(
        &self,
        a: P3,
        b: P3,
        rest: impl Fn(P2) -> f64,
        least: f64,
        most: f64,
    ) -> Option<Hop> {
        let long = dist2(xy(a), xy(b));
        let n = ((long / (self.cutter.radius / 8.0)).ceil() as usize).max(1);
        let mut z = least.max(a[2]).max(b[2]);
        let mut places = Vec::with_capacity(n + 1);
        for k in 0..=n {
            let t = k as f64 / n as f64;
            let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            let u = self.at(p);
            z = z.max(u.inner.max(rest(p)) + SAFE);
            if z >= most {
                return None;
            }
            places.push((p, u.all));
        }
        let clear = |k: usize| places[k].1 <= z && places[k - 1].1 <= z;
        let mut way: Vec<(P2, bool)> = Vec::new();
        for (k, &(p, _)) in places.iter().enumerate().skip(1) {
            match way.last_mut() {
                Some(last) if last.1 == clear(k) => last.0 = p,
                _ => way.push((p, clear(k))),
            }
        }
        Some(Hop { z, way })
    }

    /// How far straight down to `b` nothing can stand in the way.
    pub(super) fn free_to(&self, b: P3, rest: f64) -> f64 {
        self.at(xy(b)).all.max(rest).max(b[2]) + SAFE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::raster::tests::ball;

    fn been() -> Been {
        Been::new(Cutter::of(&ball(1, 6.0)), [0.0, 0.0], [60.0, 40.0], 1.0)
    }

    fn line(to: P3) -> Move {
        Move::Line { to, feed: 1.0 }
    }

    /// Rows 1 mm apart at Z -10, from Y 10 up to `y`.
    fn rows(y: usize) -> Vec<Move> {
        let mut moves = vec![Move::Rapid {
            to: [5.0, 10.0, 5.0],
        }];
        for j in 10..=y {
            let ends = if j % 2 == 0 { [5.0, 55.0] } else { [55.0, 5.0] };
            moves.extend(ends.map(|x| line([x, j as f64, -10.0])));
        }
        moves
    }

    #[test]
    fn it_is_low_over_what_is_cut_and_not_past_it() {
        let mut been = been();
        been.follow(&rows(30));
        let rest = |_: P2| -10.0;
        // Across the rows: nothing in the way.
        let hop = been.hop([30.0, 28.0, -10.0], [30.0, 14.0, -10.0], rest, -50.0, 2.0);
        let hop = hop.expect("a low way");
        // (A cusp higher than the passes.)
        assert!((hop.z + 8.0).abs() < 0.3, "{}", hop.z);
        assert_eq!(hop.way, vec![([30.0, 14.0], true)]);
        // To the next row, beside the last: a strip may stand there.
        let hop = been.hop([30.0, 30.0, -10.0], [20.0, 31.0, -10.0], rest, -50.0, 2.0);
        let hop = hop.expect("a low way");
        assert!(hop.z < -6.5 && !hop.way[0].1, "{} {:?}", hop.z, hop.way);
        // Over ground not cut: none, nor off the box.
        for to in [[30.0, 36.0, -10.0], [30.0, 2.0, -10.0], [70.0, 20.0, -10.0]] {
            let hop = been.hop([30.0, 28.0, -10.0], to, rest, -50.0, 2.0);
            assert!(hop.is_none(), "to {to:?}");
        }
        // The part in between, and the least height it may have.
        let ridge = |p: P2| {
            if (p[1] - 20.0).abs() < 1.0 {
                -6.0
            } else {
                -10.0
            }
        };
        let (a, b) = ([30.0, 28.0, -10.0], [30.0, 14.0, -10.0]);
        let z =
            |rest: &dyn Fn(P2) -> f64, least: f64| been.hop(a, b, rest, least, 2.0).map(|h| h.z);
        assert_eq!(z(&ridge, -50.0), Some(-4.0));
        assert_eq!(z(&rest, -1.0), Some(-1.0));
        assert_eq!(z(&rest, 3.0), None);
    }

    #[test]
    fn it_comes_down_quickly_only_where_nothing_stands() {
        let mut been = been();
        been.follow(&rows(30));
        assert!((been.free_to([30.0, 20.0, -10.0], -10.0) + 8.0).abs() < 0.3);
        assert!(been.free_to([30.0, 31.0, -10.0], -10.0) == f64::INFINITY);
    }
}
