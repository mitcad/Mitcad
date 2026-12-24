// SPDX-License-Identifier: MIT
//! Stock Contours on a pocket: an area open to the outside of
//! the stock is cleared from the outside in. The region's outlines are
//! what is kept (its walls and islands); where it is open, its outer
//! outline runs out beyond the stock ([`far_box`]): round a boss it is
//! that box all round (step 4), for an open pocket its walls and the
//! extensions of its open side out to it (step 5).
//!
//! The loops are the region's offsets, the farthest from its outlines
//! first, each cut off where it leaves the stock by more than the tool's
//! radius (and [`OUTSIDE`]). Where the area is open, every loop reaches
//! the outside: every depth starts with a plunge in the air beside the
//! stock, never in it; each loop then cuts at most the stepover, with the
//! material on the walls' side of it; the walls come last (the finishing
//! passes, the finish feed). The tool stays down between loops where the
//! way keeps at least the next loop's offset from every outline (straight,
//! round the box's edge, or round the islands through what is cut):
//! everything farther than that is cut already at that depth. Elsewhere
//! (a closed spot) it goes up and over and comes down by the entry,
//! beside a loop already cut round.

use super::contour::{finer_levels, shape_loops};
use super::entry::{Entry, EntrySpace, enter};
use super::path::{Outlines, Path};
use super::pocket::{PocketOp, checked_stepover, region_shape, shape_offset};
use super::{Direction, check_mill};
use crate::CamError;
use crate::geom::Contour;
use crate::tool::{EntryFeeds, Tool};
use crate::toolpath::{PathBuilder, Toolpath};

/// How far beyond the tool's radius outside the stock the loops are cut
/// off (mm): where every depth starts, clear of the stock.
pub const OUTSIDE: f64 = 1.0;

/// How many places outside the stock, the nearest first, a way in to a
/// loop inside it is looked for from.
const DOORS_TRIED: usize = 8;

/// The refusal when a loop inside the stock cannot be reached at its
/// depth from outside the stock through what is already cut there.
const NO_WAY_IN: &str = "Stock Contours cannot reach part of the area from outside the stock: \
the tool would have to come down onto uncut material there. Widen the narrow way in to that \
part, or clear it with a Pocket of its own.";

/// The box an open region's outer outline runs out to round `stock` (its
/// lowest and highest corner) for a tool of `radius`: so far out that no
/// loop offset from it reaches the cut-off box.
pub fn far_box(stock: [[f64; 2]; 2], radius: f64) -> [[f64; 2]; 2] {
    let [lo, hi] = stock;
    let grow = radius + OUTSIDE;
    let diagonal = (hi[0] - lo[0] + 2.0 * grow).hypot(hi[1] - lo[1] + 2.0 * grow);
    let far = grow + diagonal + 2.0 * radius + 10.0;
    [[lo[0] - far, lo[1] - far], [hi[0] + far, hi[1] + far]]
}

/// A loop, or the part of one inside the cut-off box, with its offset
/// from the outlines.
struct Piece {
    /// A whole loop inside the box: started where the tool is.
    closed: Option<Contour>,
    path: Path,
    offset: f64,
}

/// The toolpath of a pocket with Stock Contours: the region cleared from
/// outside `stock` (its lowest and highest corner) in.
pub(crate) fn outside_in(
    op: &PocketOp,
    tool: &Tool,
    stock: [[f64; 2]; 2],
) -> Result<Toolpath, CamError> {
    check_mill(tool, &op.cutting, &op.depths)?;
    op.heights.validate(op.depths.top)?;
    op.entry.validate()?;
    op.region.validate().map_err(CamError::new)?;
    // What the tool keeps off: the walls and the islands.
    let mut bounds = vec![op.region.outer.clone()];
    bounds.extend(op.region.islands.iter().cloned());
    // Their segments indexed for the distances asked point by point.
    let walls = Outlines::of(&bounds);
    let [lo, hi] = stock;
    if !(lo[0] < hi[0] && lo[1] < hi[1]) {
        return Err(CamError::new("The stock's outline is empty."));
    }
    let stepover = checked_stepover(op, tool, tool.flat_width())?;
    let (passes, finish_step) = op.finish.passes()?;
    let levels = finer_levels(op.depths, op.finish.finishing_stepdowns)?;
    let wall = tool.radius() + op.stock_to_leave;
    let offset = op.finish.stock_offset.unwrap_or(0.0);
    if !(offset.is_finite() && offset >= 0.0) {
        return Err(CamError::new("The stock offset must be zero or more."));
    }
    let grow = tool.radius() + OUTSIDE + offset;
    let (bl, bh) = ([lo[0] - grow, lo[1] - grow], [hi[0] + grow, hi[1] + grow]);
    let inside = |p: [f64; 2]| p[0] > bl[0] && p[0] < bh[0] && p[1] > bl[1] && p[1] < bh[1];

    // Something kept must be in the box: else the loops would come in
    // from the far outline only.
    let kept_inside = bounds.iter().any(|c| {
        let p = Path::of(c);
        let n = (p.length() / 1.0).ceil().max(4.0) as usize;
        (0..n).any(|k| {
            p.point_at(p.length() * k as f64 / n as f64)
                .is_some_and(inside)
        })
    });
    if !kept_inside {
        return Err(CamError::new(
            "Nothing stands in the stock: Stock Contours has nothing to clear round.",
        ));
    }
    // The farthest any point of the box's edge is from the outlines:
    // loops beyond it (and the radius) are all outside the box.
    let corners = [bl, [bh[0], bl[1]], bh, [bl[0], bh[1]]];
    let mut far = 0.0_f64;
    for i in 0..4 {
        let (a, b) = (corners[i], corners[(i + 1) % 4]);
        let n = ((a[0] - b[0]).hypot(a[1] - b[1]) / stepover.min(1.0))
            .ceil()
            .max(1.0) as usize;
        for k in 0..=n {
            let t = k as f64 / n as f64;
            let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            far = far.max(walls.distance(p));
        }
    }

    // The offsets: the finishing passes from the wall out, the roughing
    // beyond them a stepover apart, on past the box by the radius.
    let mut offsets: Vec<f64> = (0..passes)
        .map(|k| wall + finish_step * f64::from(k))
        .collect();
    let mut d = wall + finish_step * f64::from(passes);
    while d <= far + tool.radius() {
        offsets.push(d);
        d += stepover;
    }
    let shape = region_shape(&op.region);
    // The material is on the walls' side of each loop, as a pocket's:
    // the shape's own orientations put it on the right (climb).
    let reverse = op.direction == Direction::Conventional;
    let mut pieces: Vec<Piece> = Vec::new();
    for &offset in offsets.iter().rev() {
        let s = shape_offset(&shape, offset);
        for c in shape_loops(&s, reverse) {
            pieces.extend(clipped(&c, &inside, offset));
        }
    }
    if !pieces.iter().any(|p| (p.offset - wall).abs() < 1e-9) {
        return Err(CamError::new(
            "The area is outside the stock or too narrow for the tool: Stock Contours has \
             nothing to clear.",
        ));
    }

    // What is cut in turn, as a pocket orders it: each depth roughed and
    // finished, or by step the roughing at every depth, then each
    // finishing pass, the outermost first.
    let pass_of = |p: &Piece| -> Option<u32> {
        let k = ((p.offset - wall) / finish_step).round();
        (passes > 0 && p.offset < wall + finish_step * f64::from(passes) - 1e-9).then_some(k as u32)
    };
    let mut steps: Vec<(usize, Vec<&Piece>)> = Vec::new();
    if op.finish.order_by_step && passes > 0 {
        for li in 0..levels.len() {
            steps.push((li, pieces.iter().filter(|p| pass_of(p).is_none()).collect()));
        }
        for k in (0..passes).rev() {
            for li in 0..levels.len() {
                steps.push((
                    li,
                    pieces.iter().filter(|p| pass_of(p) == Some(k)).collect(),
                ));
            }
        }
    } else {
        for li in 0..levels.len() {
            steps.push((li, pieces.iter().collect()));
        }
    }

    // The straight way from `a` to `b` keeps `offset` from every island.
    let clear_way = |a: [f64; 2], b: [f64; 2], offset: f64| {
        let n = ((a[0] - b[0]).hypot(a[1] - b[1]) / 0.25).ceil().max(1.0) as usize;
        (0..=n).all(|k| {
            let t = k as f64 / n as f64;
            let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            walls.at_least(p, offset - 1e-3)
        })
    };
    let fits = |c: [f64; 2], radius: f64| walls.at_least(c, wall + radius - 1e-6);
    // The outlines' distance on a grid over the box, made when a link
    // first needs a way round.
    let mut field: Option<Field> = None;
    let space = EntrySpace {
        helix_fits: &fits,
        min_ramp: tool.radius(),
        max_helix_step: None,
    };
    let (feed, plunge) = (op.cutting.feed, op.cutting.plunge_feed);
    let mut b = PathBuilder::new();
    let mut entered = false;
    for (li, group) in steps {
        let z = levels[li];
        let top = if li == 0 {
            op.depths.top
        } else {
            levels[li - 1]
        };
        // The farthest loops first; of one offset, the nearest next.
        let mut left = group;
        let mut first = true;
        while !left.is_empty() {
            let at = b.at().map(|p| [p[0], p[1]]);
            let offset = left.iter().map(|p| p.offset).fold(f64::MIN, f64::max);
            let near = |p: &Piece| match (at, &p.closed) {
                (Some(a), Some(c)) => {
                    let s = c.started_near(a).vertices[0].pos();
                    (s[0] - a[0]).hypot(s[1] - a[1])
                }
                (Some(a), None) => {
                    let s = p.path.start().unwrap_or(a);
                    (s[0] - a[0]).hypot(s[1] - a[1])
                }
                _ => 0.0,
            };
            let i = (0..left.len())
                .filter(|&i| (left[i].offset - offset).abs() < 1e-9)
                .min_by(|&x, &y| near(left[x]).total_cmp(&near(left[y])))
                .expect("a piece at the offset");
            let piece = left.remove(i);
            let path = match (&piece.closed, at) {
                (Some(c), Some(a)) => Path::of(&c.started_near(a)),
                (Some(c), None) => Path::of(c),
                (None, _) => piece.path.clone(),
            };
            let Some(start) = path.start() else {
                continue;
            };
            let here = b.at();
            let level = !first && here.is_some_and(|h| (h[2] - z).abs() < 1e-9);
            let from = here.map(|h| [h[0], h[1]]).unwrap_or(start);
            // From the end of a cut-off loop to the start of the next,
            // round the box's edge: in the air outside the stock.
            let round = if level && piece.closed.is_none() {
                box_way(bl, bh, from, start)
            } else {
                None
            };
            if level && clear_way(from, start, piece.offset) {
                b.line([start[0], start[1], z], feed);
            } else if let Some(way) = round {
                for q in way {
                    b.line([q[0], q[1], z], feed);
                }
            } else if let Some(way) = level
                .then(|| {
                    field
                        .get_or_insert_with(|| Field::new(&walls, bl, bh))
                        .route(from, start, piece.offset, &clear_way)
                })
                .flatten()
            {
                // Round the outlines through what is cut at this depth.
                for q in way {
                    b.line([q[0], q[1], z], feed);
                }
            } else if piece.closed.is_some() {
                // A whole loop lies in the stock: the tool never comes
                // down onto it. Down in the air where a cut-off loop
                // starts outside the stock (the nearest first), then in at
                // this depth through what is cut; refused in words when
                // there is no such way in.
                let gap = |p: [f64; 2]| (p[0] - start[0]).hypot(p[1] - start[1]);
                let mut doors: Vec<[f64; 2]> = pieces
                    .iter()
                    .filter(|p| p.closed.is_none() && p.offset >= piece.offset - 1e-9)
                    .filter_map(|p| p.path.start())
                    .collect();
                doors.sort_by(|p, q| gap(*p).total_cmp(&gap(*q)));
                let field = field.get_or_insert_with(|| Field::new(&walls, bl, bh));
                let Some((door, way)) = doors.iter().take(DOORS_TRIED).find_map(|&door| {
                    field
                        .route(door, start, piece.offset, &clear_way)
                        .map(|way| (door, way))
                }) else {
                    return Err(CamError::new(NO_WAY_IN).placed_at([start[0], start[1], z]));
                };
                let hop = if entered {
                    op.heights.retract
                } else {
                    op.heights.clearance
                };
                b.retract_to(door, hop);
                b.rapid([door[0], door[1], op.heights.approach()]);
                b.line([door[0], door[1], z], plunge);
                for q in way {
                    b.line([q[0], q[1], z], feed);
                }
                entered = true;
            } else {
                let hop = if entered {
                    op.heights.retract
                } else {
                    op.heights.clearance
                };
                b.retract_to(start, hop);
                b.rapid([start[0], start[1], op.heights.approach()]);
                // A cut-off loop starts outside the stock: straight down
                // there in the air.
                enter(
                    &mut b,
                    &Entry::Plunge,
                    &path,
                    top,
                    z,
                    EntryFeeds::same(plunge),
                    &space,
                );
                entered = true;
            }
            if (piece.offset - wall).abs() < 1e-9 {
                let f = &op.finish;
                let at_wall = f.finish_feed.unwrap_or(feed);
                let mut cut = path.clone();
                if piece.closed.is_some() {
                    if f.repeat_finishing {
                        cut = cut.joined(&path);
                    }
                    let overlap = f.finishing_overlap.min(path.length());
                    if overlap > 1e-9 {
                        cut = cut.joined(&path.slice(0.0, overlap));
                    }
                }
                cut.cut(&mut b, z, z, at_wall);
            } else {
                path.cut(&mut b, z, z, feed);
            }
            first = false;
        }
    }
    let end = b.at().expect("the tool is placed");
    b.rapid([end[0], end[1], op.heights.clearance]);
    Ok(b.finish())
}

/// The distance from the outlines at the nodes of a grid over the box.
struct Field {
    lo: [f64; 2],
    step: f64,
    nx: usize,
    ny: usize,
    dist: Vec<f64>,
}

impl Field {
    /// At most this many nodes: the step grows on a big box.
    const MAX_NODES: f64 = 400_000.0;

    fn new(outlines: &Outlines, lo: [f64; 2], hi: [f64; 2]) -> Field {
        let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
        let step = 0.5_f64.max((w * h / Self::MAX_NODES).sqrt());
        let nx = (w / step).ceil() as usize + 1;
        let ny = (h / step).ceil() as usize + 1;
        let mut dist = Vec::with_capacity(nx * ny);
        for j in 0..ny {
            for i in 0..nx {
                let p = [lo[0] + i as f64 * step, lo[1] + j as f64 * step];
                dist.push(outlines.distance(p));
            }
        }
        Field {
            lo,
            step,
            nx,
            ny,
            dist,
        }
    }

    fn at(&self, n: usize) -> [f64; 2] {
        [
            self.lo[0] + (n % self.nx) as f64 * self.step,
            self.lo[1] + (n / self.nx) as f64 * self.step,
        ]
    }

    /// A way at the depth from `a` to `b` keeping `offset` from every
    /// island (`clear` checks a straight stretch): through the nodes far
    /// enough from them that the moves between neighbours keep it too,
    /// then straightened. None when there is none.
    fn route(
        &self,
        a: [f64; 2],
        b: [f64; 2],
        offset: f64,
        clear: &dyn Fn([f64; 2], [f64; 2], f64) -> bool,
    ) -> Option<Vec<[f64; 2]>> {
        let free = |n: usize| self.dist[n] >= offset + 0.75 * self.step;
        // A free node near `p` reached straight from it.
        let near = |p: [f64; 2]| -> Option<usize> {
            let ci = ((p[0] - self.lo[0]) / self.step).round() as i64;
            let cj = ((p[1] - self.lo[1]) / self.step).round() as i64;
            let mut best: Option<(f64, usize)> = None;
            for dj in -3..=3 {
                for di in -3..=3 {
                    let (i, j) = (ci + di, cj + dj);
                    if i < 0 || j < 0 || i >= self.nx as i64 || j >= self.ny as i64 {
                        continue;
                    }
                    let n = j as usize * self.nx + i as usize;
                    let q = self.at(n);
                    let d = (q[0] - p[0]).hypot(q[1] - p[1]);
                    if free(n) && best.is_none_or(|(bd, _)| d < bd) && clear(p, q, offset) {
                        best = Some((d, n));
                    }
                }
            }
            best.map(|(_, n)| n)
        };
        let (from, to) = (near(a)?, near(b)?);
        // Breadth first over the free nodes, eight neighbours each.
        let mut came: Vec<usize> = vec![usize::MAX; self.dist.len()];
        let mut queue = std::collections::VecDeque::from([from]);
        came[from] = from;
        while let Some(n) = queue.pop_front() {
            if n == to {
                break;
            }
            let (i, j) = ((n % self.nx) as i64, (n / self.nx) as i64);
            for (di, dj) in [
                (1, 0),
                (-1, 0),
                (0, 1),
                (0, -1),
                (1, 1),
                (1, -1),
                (-1, 1),
                (-1, -1),
            ] {
                let (x, y) = (i + di, j + dj);
                if x < 0 || y < 0 || x >= self.nx as i64 || y >= self.ny as i64 {
                    continue;
                }
                let m = y as usize * self.nx + x as usize;
                if came[m] == usize::MAX && free(m) {
                    came[m] = n;
                    queue.push_back(m);
                }
            }
        }
        if came[to] == usize::MAX {
            return None;
        }
        let mut nodes = vec![to];
        while *nodes.last().expect("a node") != from {
            nodes.push(came[*nodes.last().expect("a node")]);
        }
        nodes.reverse();
        let mut points = vec![a];
        points.extend(nodes.into_iter().map(|n| self.at(n)));
        points.push(b);
        // Straightened: from each point on to the farthest of the next
        // ones reached straight.
        let mut out = Vec::new();
        let mut i = 0;
        while i + 1 < points.len() {
            let mut j = i + 1;
            while j + 1 < points.len() && clear(points[i], points[j + 1], offset) {
                j += 1;
            }
            out.push(points[j]);
            i = j;
        }
        Some(out)
    }
}

/// The shorter way round the edge of the box (`lo`, `hi`) from `a` to
/// `b`, both on it: the corners passed and `b`. None when either is off
/// the edge.
fn box_way(lo: [f64; 2], hi: [f64; 2], a: [f64; 2], b: [f64; 2]) -> Option<Vec<[f64; 2]>> {
    let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
    let perimeter = 2.0 * (w + h);
    // The distance along the edge from the lowest corner, anticlockwise.
    let along = |p: [f64; 2]| -> Option<f64> {
        let tol = 1e-6;
        if (p[1] - lo[1]).abs() < tol {
            Some(p[0] - lo[0])
        } else if (p[0] - hi[0]).abs() < tol {
            Some(w + p[1] - lo[1])
        } else if (p[1] - hi[1]).abs() < tol {
            Some(w + h + hi[0] - p[0])
        } else if (p[0] - lo[0]).abs() < tol {
            Some(2.0 * w + h + hi[1] - p[1])
        } else {
            None
        }
    };
    let (sa, sb) = (along(a)?, along(b)?);
    let corners = [
        (0.0, lo),
        (w, [hi[0], lo[1]]),
        (w + h, hi),
        (2.0 * w + h, [lo[0], hi[1]]),
    ];
    let forward = (sb - sa).rem_euclid(perimeter);
    let ahead = forward <= perimeter / 2.0;
    let gone = if ahead { forward } else { perimeter - forward };
    let distance = |s: f64| {
        if ahead {
            (s - sa).rem_euclid(perimeter)
        } else {
            (sa - s).rem_euclid(perimeter)
        }
    };
    let mut passed: Vec<(f64, [f64; 2])> = corners
        .iter()
        .map(|&(s, c)| (distance(s), c))
        .filter(|&(d, _)| d > 1e-9 && d < gone - 1e-9)
        .collect();
    passed.sort_by(|p, q| p.0.total_cmp(&q.0));
    let mut out: Vec<[f64; 2]> = passed.into_iter().map(|(_, c)| c).collect();
    out.push(b);
    Some(out)
}

/// The parts of the closed loop `c` inside the box: the whole loop when
/// it does not cross the box's edge and is inside it, none when outside.
fn clipped(c: &Contour, inside: &dyn Fn([f64; 2]) -> bool, offset: f64) -> Vec<Piece> {
    let path = Path::of(c);
    let total = path.length();
    if total <= 1e-6 {
        return Vec::new();
    }
    let n = (total / 0.2).ceil().max(8.0) as usize;
    let at = |t: f64| path.point_at(t.clamp(0.0, total)).unwrap_or([0.0, 0.0]);
    let ts: Vec<f64> = (0..=n).map(|k| total * k as f64 / n as f64).collect();
    let ins: Vec<bool> = ts.iter().map(|&t| inside(at(t))).collect();
    // The crossings of the box's edge along the loop: (length, entering).
    let mut crossings: Vec<(f64, bool)> = Vec::new();
    for k in 0..n {
        if ins[k] != ins[k + 1] {
            let (mut a, mut b) = (ts[k], ts[k + 1]);
            for _ in 0..48 {
                let m = (a + b) / 2.0;
                if inside(at(m)) == ins[k] {
                    a = m;
                } else {
                    b = m;
                }
            }
            crossings.push(((a + b) / 2.0, !ins[k]));
        }
    }
    if crossings.is_empty() {
        return if ins[0] {
            vec![Piece {
                closed: Some(c.clone()),
                path,
                offset,
            }]
        } else {
            Vec::new()
        };
    }
    let m = crossings.len();
    let mut out = Vec::new();
    for (i, &(t0, entering)) in crossings.iter().enumerate() {
        if !entering {
            continue;
        }
        let (t1, _) = crossings[(i + 1) % m];
        let piece = if t1 > t0 {
            path.slice(t0, t1)
        } else {
            path.slice(t0, total).joined(&path.slice(0.0, t1))
        };
        if piece.length() > 1e-3 {
            out.push(Piece {
                closed: None,
                path: piece,
                offset,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Region;
    use crate::ops::contour::FinishingPasses;
    use crate::ops::path::distance_to;
    use crate::ops::pocket::tests::{assert_cleared, floor_points};
    use crate::ops::{Depths, Heights, pocket};
    use crate::tool::Cutting;
    use crate::toolpath::Move;

    /// A 60 x 40 stock with a 20 x 10 boss in its middle.
    const STOCK: [[f64; 2]; 2] = [[0.0, 0.0], [60.0, 40.0]];

    /// The outer outline round the stock for a 6 mm tool.
    fn far() -> Contour {
        let [lo, hi] = far_box(STOCK, 3.0);
        Contour::rectangle(lo, hi)
    }

    fn boss() -> Contour {
        Contour::rectangle([20.0, 15.0], [40.0, 25.0])
    }

    fn op(islands: Vec<Contour>) -> PocketOp {
        let mut o = PocketOp {
            region: Region::new(far(), islands),
            stepover: None,
            direction: Direction::Climb,
            depths: Depths {
                top: 0.0,
                bottom: -4.0,
                step_down: 2.0,
            },
            heights: Heights {
                clearance: 10.0,
                retract: 2.0,
                feed: None,
            },
            stock_to_leave: 0.0,
            cutting: Cutting {
                spindle_rpm: 18000.0,
                feed: 1000.0,
                plunge_feed: 300.0,
                ramp_feed: None,
            },
            entry: Entry::Plunge,
            adaptive: None,
            finish: Default::default(),
        };
        o.finish.stock_contours = Some(STOCK);
        o
    }

    /// Whether the tool there is clear of the stock (by more than its
    /// radius outside the stock's outline).
    fn outside_stock(p: [f64; 3], radius: f64) -> bool {
        p[0] <= STOCK[0][0] - radius
            || p[0] >= STOCK[1][0] + radius
            || p[1] <= STOCK[0][1] - radius
            || p[1] >= STOCK[1][1] + radius
    }

    /// Each move with where it starts.
    fn moves(p: &Toolpath) -> Vec<([f64; 3], Move)> {
        let mut at = [0.0, 0.0, 100.0];
        p.moves
            .iter()
            .map(|m| {
                let from = at;
                at = m.to();
                (from, *m)
            })
            .collect()
    }

    #[test]
    fn a_boss_is_cleared_round_from_outside_the_stock_in_to_its_wall() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let o = op(vec![boss()]);
        let p = pocket(&o, &tool).unwrap();
        let r = tool.radius();
        // Every way down to a depth is a straight plunge in the air
        // outside the stock; the tool never rapids below the top inside it.
        let mut plunges = 0;
        for (from, m) in moves(&p) {
            let to = m.to();
            match m {
                Move::Rapid { .. } => {
                    assert!(
                        to[2] >= 0.0 - 1e-9 || (outside_stock(from, r) && outside_stock(to, r)),
                        "a rapid into the stock {from:?} -> {to:?}"
                    );
                }
                _ if to[2] < from[2] - 1e-9 => {
                    plunges += 1;
                    assert!(
                        outside_stock(to, r - 1e-6),
                        "a plunge in the stock at {to:?}"
                    );
                }
                _ => {}
            }
        }
        assert_eq!(plunges, 2, "one plunge per depth");
        // Nothing comes nearer the boss than the tool's radius, and the
        // stock round it is cleared at each depth.
        for z in [-2.0, -4.0] {
            for q in floor_points(&p, z) {
                assert!(
                    distance_to(&[boss()], q) >= r - 0.02,
                    "into the boss at {q:?}"
                );
                assert!(!boss().contains(q), "inside the boss at {q:?}");
            }
            assert_cleared(&o.region, &tool, &p, z);
        }
        // The boss's wall is the last loop of each depth.
        let last_floor = floor_points(&p, -4.0);
        let tail = &last_floor[last_floor.len() - 20..];
        for q in tail {
            assert!((distance_to(&[boss()], *q) - r).abs() < 0.02, "{q:?}");
        }
    }

    #[test]
    fn two_bosses_finishing_passes_and_the_finish_feed() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let second = Contour::rectangle([45.0, 5.0], [52.0, 12.0]);
        let mut o = op(vec![boss(), second.clone()]);
        o.finish.finishing = Some(FinishingPasses {
            passes: 1,
            stepover: 0.5,
        });
        o.finish.finish_feed = Some(400.0);
        let p = pocket(&o, &tool).unwrap();
        let r = tool.radius();
        for z in [-2.0, -4.0] {
            for q in floor_points(&p, z) {
                assert!(
                    distance_to(&[boss(), second.clone()], q) >= r - 0.02,
                    "into a boss at {q:?}"
                );
            }
            assert_cleared(&o.region, &tool, &p, z);
        }
        // The finish feed only on the walls' loops.
        let mut at = [0.0; 3];
        for m in &p.moves {
            if let Move::Line { to, feed } | Move::Arc { to, feed, .. } = *m
                && (feed - 400.0).abs() < 1e-9
                && (to[2] - at[2]).abs() < 1e-9
            {
                let d = distance_to(&[boss(), second.clone()], [to[0], to[1]]);
                assert!((d - r).abs() < 1e-3, "finish feed off the wall at {to:?}");
            }
            at = m.to();
        }
        // Down once a depth, outside the stock: between the bosses the
        // tool stays down, round them through what is cut.
        let downs: Vec<[f64; 3]> = moves(&p)
            .into_iter()
            .filter(|(from, m)| !matches!(m, Move::Rapid { .. }) && m.to()[2] < from[2] - 1e-9)
            .map(|(_, m)| m.to())
            .collect();
        assert_eq!(downs.len(), 2, "{downs:?}");
        for d in &downs {
            assert!(outside_stock(*d, r - 1e-6), "{downs:?}");
        }
    }

    #[test]
    fn an_open_pocket_is_cut_from_its_open_side_in_to_its_walls() {
        // Walls at X10, X40 and Y25; open at the front (Y0), its sides
        // run on out to the far box.
        let tool = Tool::flat_end_mill(1, 6.0);
        let low = far_box(STOCK, 3.0)[0][1];
        let outer = Contour::polygon(&[[10.0, low], [40.0, low], [40.0, 25.0], [10.0, 25.0]]);
        let mut o = op(vec![]);
        o.region = Region::new(outer, vec![]);
        let p = pocket(&o, &tool).unwrap();
        let r = tool.radius();
        let downs: Vec<[f64; 3]> = moves(&p)
            .into_iter()
            .filter(|(from, m)| !matches!(m, Move::Rapid { .. }) && m.to()[2] < from[2] - 1e-9)
            .map(|(_, m)| m.to())
            .collect();
        assert_eq!(downs.len(), 2, "{downs:?}");
        for d in &downs {
            assert!(d[1] <= -r + 1e-6, "down in the stock at {d:?}");
        }
        for z in [-2.0, -4.0] {
            for q in floor_points(&p, z) {
                assert!(
                    q[0] >= 13.0 - 1e-6 && q[0] <= 37.0 + 1e-6 && q[1] <= 22.0 + 1e-6,
                    "into a wall at {q:?}"
                );
                assert!(q[1] >= -r - OUTSIDE - 1e-6, "{q:?}");
            }
            assert_cleared(&o.region, &tool, &p, z);
        }
    }

    #[test]
    fn without_islands_it_is_refused() {
        let tool = Tool::flat_end_mill(1, 6.0);
        assert!(pocket(&op(vec![]), &tool).is_err());
        let mut o = op(vec![]);
        o.adaptive = Some(Default::default());
        assert!(pocket(&o, &tool).is_err());
    }

    /// Each move that goes down while it cuts (not a rapid), where it ends.
    fn downs(p: &Toolpath) -> Vec<[f64; 3]> {
        moves(p)
            .into_iter()
            .filter(|(from, m)| !matches!(m, Move::Rapid { .. }) && m.to()[2] < from[2] - 1e-9)
            .map(|(_, m)| m.to())
            .collect()
    }

    #[test]
    fn by_step_the_finishing_pass_round_a_boss_comes_down_outside_the_stock() {
        // The finishing loop round the boss lies wholly in the stock: at
        // each depth the tool comes down outside the stock and goes in at
        // the depth through what the roughing cut, never down onto it.
        let tool = Tool::flat_end_mill(1, 6.0);
        let mut o = op(vec![boss()]);
        o.finish.finishing = Some(FinishingPasses {
            passes: 1,
            stepover: 0.5,
        });
        o.finish.finish_feed = Some(400.0);
        o.finish.order_by_step = true;
        let p = pocket(&o, &tool).unwrap();
        let r = tool.radius();
        let downs = downs(&p);
        // The roughing's two depths, then the finishing pass's two.
        assert_eq!(downs.len(), 4, "{downs:?}");
        for d in &downs {
            assert!(outside_stock(*d, r - 1e-6), "down in the stock at {d:?}");
        }
        for (from, m) in moves(&p) {
            if matches!(m, Move::Rapid { .. }) {
                let to = m.to();
                assert!(
                    to[2] >= 0.0 - 1e-9 || (outside_stock(from, r) && outside_stock(to, r)),
                    "a rapid into the stock {from:?} -> {to:?}"
                );
            }
        }
        for z in [-2.0, -4.0] {
            for q in floor_points(&p, z) {
                assert!(
                    distance_to(&[boss()], q) >= r - 0.02,
                    "into the boss at {q:?}"
                );
            }
            assert_cleared(&o.region, &tool, &p, z);
        }
    }

    #[test]
    fn a_part_of_the_area_with_no_way_in_from_outside_is_refused_in_words() {
        // A C-shaped boss whose hollow opens by a slot narrower than the
        // tool: the hollow can only be reached by coming down onto it.
        let tool = Tool::flat_end_mill(1, 6.0);
        let c = Contour::polygon(&[
            [15.0, 10.0],
            [45.0, 10.0],
            [45.0, 19.0],
            [42.0, 19.0],
            [42.0, 13.0],
            [18.0, 13.0],
            [18.0, 27.0],
            [42.0, 27.0],
            [42.0, 21.0],
            [45.0, 21.0],
            [45.0, 30.0],
            [15.0, 30.0],
        ]);
        let e = pocket(&op(vec![c]), &tool).unwrap_err();
        assert_eq!(e.message, NO_WAY_IN);
        assert!(e.at.is_some());
    }
}
