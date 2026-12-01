// SPDX-License-Identifier: MIT
//! The live wire (Mortensen and Barrett, 1995, "intelligent scissors"):
//! the path between two points that follows the strongest edge, as the
//! least-cost path over the pixels by Dijkstra's method. A pixel costs
//! little on an edge (a ridge of the gradient over the threshold) and
//! where the gradient is strong, much elsewhere; a step costs its length
//! times the cost of the pixel it enters.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::edges::Edges;
use crate::grey::Mask;
use crate::path::Path;

/// What a step onto a pixel costs: a share for not being an edge pixel,
/// one for a weak gradient, and a little for any step (so that of two
/// equally good paths the shorter is taken).
pub fn pixel_cost(edges: &Edges, i: usize) -> f32 {
    let not_edge = if edges.edge[i] { 0.0 } else { 1.0 };
    0.05 + 0.5 * not_edge + 0.45 * (1.0 - edges.relative(i))
}

/// The pixel holding place `p`, clamped into the image.
pub fn pixel_at(edges: &Edges, p: [f64; 2]) -> usize {
    let x = (p[0].floor().max(0.0) as usize).min(edges.width - 1);
    let y = (p[1].floor().max(0.0) as usize).min(edges.height - 1);
    y * edges.width + x
}

/// The edge pixel nearest `p` within `radius` pixels, weighed by its
/// strength (a strong edge a little further is taken before a weak one);
/// the pixel at `p` when no edge pixel is that near.
pub fn snap(edges: &Edges, p: [f64; 2], radius: f64) -> usize {
    let here = pixel_at(edges, p);
    let r = radius.ceil() as isize;
    let (cx, cy) = ((here % edges.width) as isize, (here / edges.width) as isize);
    let mut best: Option<(f64, usize)> = None;
    for dy in -r..=r {
        for dx in -r..=r {
            let (x, y) = (cx + dx, cy + dy);
            if x < 0 || y < 0 || x >= edges.width as isize || y >= edges.height as isize {
                continue;
            }
            let i = y as usize * edges.width + x as usize;
            if !edges.edge[i] {
                continue;
            }
            let at = edges.place(i);
            let d = (at[0] - p[0]).hypot(at[1] - p[1]);
            if d > radius {
                continue;
            }
            let score = d / radius - 0.5 * f64::from(edges.relative(i));
            if best.is_none_or(|(s, _)| score < s) {
                best = Some((score, i));
            }
        }
    }
    best.map_or(here, |(_, i)| i)
}

/// The least-cost path from one of `from` (each pixel with the cost of
/// starting there) to a pixel `to` accepts (with the cost of ending there),
/// through pixels inside `window` `[x0, y0, x1, y1)` (and `allowed`, when
/// given), with `cost` per pixel entered. The pixels in order; None when
/// no path stays inside.
pub fn least_cost(
    width: usize,
    window: [usize; 4],
    from: &[(usize, f32)],
    to: &dyn Fn(usize) -> Option<f32>,
    cost: &dyn Fn(usize) -> f32,
    allowed: Option<&Mask>,
) -> Option<Vec<usize>> {
    let [x0, y0, x1, y1] = window;
    let ww = x1 - x0;
    let local = |i: usize| -> Option<usize> {
        let (x, y) = (i % width, i / width);
        (x >= x0 && x < x1 && y >= y0 && y < y1).then(|| (y - y0) * ww + (x - x0))
    };
    let size = ww * (y1 - y0);
    let mut distance = vec![f32::INFINITY; size];
    let mut back = vec![usize::MAX; size];
    let mut heap: BinaryHeap<Reverse<(u32, usize)>> = BinaryHeap::new();
    let ok = |i: usize| allowed.is_none_or(|m| m.set[i]);
    for &(f, start) in from {
        let start = start.max(0.0);
        if let Some(l) = local(f)
            && ok(f)
            && start < distance[l]
        {
            distance[l] = start;
            heap.push(Reverse((start.to_bits(), f)));
        }
    }
    const STEPS: [(isize, isize, f32); 8] = [
        (1, 0, 1.0),
        (-1, 0, 1.0),
        (0, 1, 1.0),
        (0, -1, 1.0),
        (1, 1, std::f32::consts::SQRT_2),
        (-1, 1, std::f32::consts::SQRT_2),
        (1, -1, std::f32::consts::SQRT_2),
        (-1, -1, std::f32::consts::SQRT_2),
    ];
    // The best end so far, with its total.
    let mut reached: Option<(f32, usize)> = None;
    while let Some(Reverse((bits, i))) = heap.pop() {
        let d = f32::from_bits(bits);
        if reached.is_some_and(|(total, _)| d >= total) {
            break;
        }
        let l = local(i).expect("inside the window");
        if d > distance[l] {
            continue;
        }
        if let Some(end) = to(i) {
            let total = d + end.max(0.0);
            if reached.is_none_or(|(best, _)| total < best) {
                reached = Some((total, i));
            }
        }
        let (x, y) = ((i % width) as isize, (i / width) as isize);
        for (dx, dy, length) in STEPS {
            let (nx, ny) = (x + dx, y + dy);
            if nx < x0 as isize || ny < y0 as isize || nx >= x1 as isize || ny >= y1 as isize {
                continue;
            }
            let j = ny as usize * width + nx as usize;
            if !ok(j) {
                continue;
            }
            let lj = (ny as usize - y0) * ww + (nx as usize - x0);
            let nd = d + length * cost(j);
            if nd < distance[lj] {
                distance[lj] = nd;
                back[lj] = i;
                // Non-negative floats order as their bits.
                heap.push(Reverse((nd.to_bits(), j)));
            }
        }
    }
    let (_, mut i) = reached?;
    let mut path = vec![i];
    loop {
        let previous = back[local(i).expect("inside the window")];
        if previous == usize::MAX {
            break;
        }
        path.push(previous);
        i = previous;
    }
    path.reverse();
    Some(path)
}

/// The window around two pixels with room for a path that bends away
/// from the straight line between them.
pub fn window(edges: &Edges, a: usize, b: usize) -> [usize; 4] {
    let w = edges.width;
    let (ax, ay, bx, by) = (a % w, a / w, b % w, b / w);
    let span = ax.abs_diff(bx).max(ay.abs_diff(by));
    let margin = (span / 2).max(24);
    [
        ax.min(bx).saturating_sub(margin),
        ay.min(by).saturating_sub(margin),
        (ax.max(bx) + margin + 1).min(w),
        (ay.max(by) + margin + 1).min(edges.height),
    ]
}

/// The live wire from `a` to `b` (pixel coordinates), each end first moved
/// to the strongest edge within `snap_radius` pixels: the pixels' ridge
/// places, from the first to the last.
pub fn wire(edges: &Edges, a: [f64; 2], b: [f64; 2], snap_radius: f64) -> Option<Vec<[f64; 2]>> {
    let from = snap(edges, a, snap_radius);
    let to = snap(edges, b, snap_radius);
    if from == to {
        return Some(vec![edges.place(from)]);
    }
    let window = window(edges, from, to);
    let pixels = least_cost(
        edges.width,
        window,
        &[(from, 0.0)],
        &|i| (i == to).then_some(0.0),
        &|i| pixel_cost(edges, i),
        None,
    )?;
    Some(pixels.iter().map(|&i| edges.place(i)).collect())
}

/// The live wire through the points in order (and back to the first when
/// `closed`), smoothed once.
pub fn through(edges: &Edges, points: &[[f64; 2]], closed: bool, snap_radius: f64) -> Option<Path> {
    let mut all: Vec<[f64; 2]> = Vec::new();
    let mut legs: Vec<([f64; 2], [f64; 2])> = points.windows(2).map(|w| (w[0], w[1])).collect();
    if closed && points.len() > 2 {
        legs.push((points[points.len() - 1], points[0]));
    }
    for (a, b) in legs {
        let piece = wire(edges, a, b, snap_radius)?;
        let skip = usize::from(!all.is_empty());
        all.extend(piece.into_iter().skip(skip));
    }
    if closed && all.len() > 2 {
        all.pop();
    }
    let path = Path {
        points: all,
        closed: closed && points.len() > 2,
    };
    Some(path.without_repeats(1e-9).smoothed(1))
}
