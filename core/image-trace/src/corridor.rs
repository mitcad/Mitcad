// SPDX-License-Identifier: MIT
//! A brushed corridor: the pixels within half the brush width of the
//! stroke the user brushed. In it the tool looks for one line that runs
//! from the corridor's start to its end without leaving it:
//!
//! - a thin stroke of ink: when the ink inside the corridor joins its two
//!   ends and is narrower than half the brush, the stroke's middle line
//!   (the least-cost path through the ink, the cost falling towards the
//!   ink's middle by its distance from the paper);
//! - else one edge: the live wire's least-cost path over the edge
//!   strength from the pixels at the start to those at the end, kept
//!   inside the corridor. A path that runs mostly off edges is no edge.

use crate::edges::Edges;
use crate::grey::{Grey, Mask};
use crate::livewire::{least_cost, pixel_cost};
use crate::outline::{dark_ink, otsu};
use crate::path::Path;

/// What was found in a corridor.
#[derive(Debug, Clone, PartialEq)]
pub enum Found {
    /// The middle line of a thin stroke.
    Stroke(Path),
    /// One edge.
    Edge(Path),
}

/// The share of a path's pixels that must be edge pixels for it to be an
/// edge.
const ON_EDGES: f64 = 0.6;

/// The line along the corridor `line` (pixel coordinates) of brush width
/// `width` (pixels), or why there is none, in words.
pub fn follow(grey: &Grey, edges: &Edges, line: &[[f64; 2]], width: f64) -> Result<Found, String> {
    if line.len() < 2 {
        return Err("the corridor needs a stroke, not a point".to_owned());
    }
    let radius = (width / 2.0).max(1.0);
    let (w, h) = (grey.width, grey.height);
    let corridor = Mask::stroke(w, h, line, radius);
    if corridor.count() == 0 {
        return Err("the corridor lies outside the image".to_owned());
    }
    let first = line[0];
    let last = line[line.len() - 1];
    let centre = |i: usize| [(i % w) as f64 + 0.5, (i / w) as f64 + 0.5];
    let near = |p: [f64; 2], i: usize| -> bool {
        let c = centre(i);
        (c[0] - p[0]).hypot(c[1] - p[1]) <= radius
    };
    // The stroke's way at its two ends.
    let way = |a: [f64; 2], b: [f64; 2]| -> [f64; 2] {
        let d = [b[0] - a[0], b[1] - a[1]];
        let n = d[0].hypot(d[1]);
        if n > 0.0 {
            [d[0] / n, d[1] / n]
        } else {
            [0.0, 0.0]
        }
    };
    let start_way = line
        .iter()
        .find(|p| (p[0] - first[0]).hypot(p[1] - first[1]) > 1e-9)
        .map_or([0.0, 0.0], |p| way(first, *p));
    let end_way = line
        .iter()
        .rev()
        .find(|p| (p[0] - last[0]).hypot(p[1] - last[1]) > 1e-9)
        .map_or([0.0, 0.0], |p| way(*p, last));
    // Starting ahead of the stroke's start, or ending short of its end,
    // costs more than any pixel on the way: the line found runs the
    // corridor's whole length.
    let ahead = |i: usize| -> f32 {
        let c = centre(i);
        ((c[0] - first[0]) * start_way[0] + (c[1] - first[1]) * start_way[1]).max(0.0) as f32
    };
    let short = |i: usize| -> f32 {
        let c = centre(i);
        ((last[0] - c[0]) * end_way[0] + (last[1] - c[1]) * end_way[1]).max(0.0) as f32
    };
    let start: Vec<(usize, f32)> = (0..w * h)
        .filter(|&i| corridor.set[i] && near(first, i))
        .map(|i| (i, ahead(i)))
        .collect();
    let at_end = |i: usize| -> Option<f32> { (corridor.set[i] && near(last, i)).then(|| short(i)) };
    let window = corridor.bounds().expect("not empty");
    if let Some(path) = stroke(grey, &corridor, &start, &at_end, window, radius) {
        return Ok(Found::Stroke(path));
    }
    let edge_start: Vec<(usize, f32)> = start
        .iter()
        .copied()
        .filter(|&(i, _)| edges.edge[i])
        .collect();
    let from = if edge_start.is_empty() {
        start.clone()
    } else {
        edge_start
    };
    let pixels = least_cost(
        w,
        window,
        &from,
        &|i| at_end(i).filter(|_| edges.edge[i]),
        &|i| pixel_cost(edges, i),
        Some(&corridor),
    )
    .ok_or("no edge runs inside the corridor from its start to its end")?;
    let on = pixels.iter().filter(|&&i| edges.edge[i]).count();
    if (on as f64) < ON_EDGES * pixels.len() as f64 {
        return Err("no edge runs inside the corridor from its start to its end".to_owned());
    }
    let points = pixels.iter().map(|&i| edges.place(i)).collect();
    Ok(Found::Edge(Path::open(points).smoothed(1)))
}

/// The middle line of a thin stroke that joins the corridor's ends, if
/// there is one.
fn stroke(
    grey: &Grey,
    corridor: &Mask,
    start: &[(usize, f32)],
    at_end: &dyn Fn(usize) -> Option<f32>,
    window: [usize; 4],
    radius: f64,
) -> Option<Path> {
    let (w, h) = (grey.width, grey.height);
    // The level of the corridor's own pixels.
    let inside: Vec<f32> = (0..w * h)
        .filter(|&i| corridor.set[i])
        .map(|i| grey.values[i])
        .collect();
    let local = Grey {
        width: inside.len(),
        height: 1,
        values: inside,
    };
    let level = otsu(&local);
    let dark = dark_ink(&local, level);
    let ink: Vec<bool> = (0..w * h)
        .map(|i| {
            corridor.set[i]
                && if dark {
                    grey.values[i] < level
                } else {
                    grey.values[i] >= level
                }
        })
        .collect();
    // Too little contrast for ink.
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for v in &local.values {
        lo = lo.min(*v);
        hi = hi.max(*v);
    }
    if hi - lo < 0.15 {
        return None;
    }
    // A stroke runs through the corridor: its ink meets the corridor's
    // sides only where it enters and leaves, not all along (as the ink of
    // a filled shape beside the corridor's middle does).
    let [x0, y0, x1, y1] = window;
    let (mut sides, mut inked) = (0usize, 0usize);
    for y in y0..y1 {
        for x in x0..x1 {
            let i = y * w + x;
            if !corridor.set[i] {
                continue;
            }
            let side = x == 0
                || y == 0
                || x + 1 == w
                || y + 1 == h
                || !corridor.set[i - 1]
                || !corridor.set[i + 1]
                || !corridor.set[i - w]
                || !corridor.set[i + w];
            if side {
                sides += 1;
                inked += usize::from(ink[i]);
            }
        }
    }
    if inked * 5 > sides {
        return None;
    }
    let depth = distance_inside(&ink, w, h);
    let deepest = window_max(&depth, w, window);
    // A stroke narrower than half the brush: at most a quarter of the
    // brush deep.
    if deepest <= 0.0 || f64::from(deepest) > radius / 2.0 {
        return None;
    }
    let mask = Mask {
        width: w,
        height: h,
        set: ink,
    };
    let from: Vec<(usize, f32)> = start
        .iter()
        .copied()
        .filter(|&(i, _)| mask.set[i])
        .map(|(i, c)| (i, c * (1.1 + deepest)))
        .collect();
    if from.is_empty() {
        return None;
    }
    let pixels = least_cost(
        w,
        window,
        &from,
        &|i| {
            at_end(i)
                .filter(|_| mask.set[i])
                .map(|c| c * (1.1 + deepest))
        },
        &|i| 0.1 + (deepest - depth[i]).max(0.0),
        Some(&mask),
    )?;
    let points = pixels
        .iter()
        .map(|&i| [(i % w) as f64 + 0.5, (i / w) as f64 + 0.5])
        .collect();
    Some(Path::open(points).smoothed(2))
}

/// Each set pixel's distance from the nearest unset one (a chamfer
/// distance, 1 across and 1.4 diagonally); 0 for unset pixels.
fn distance_inside(set: &[bool], w: usize, h: usize) -> Vec<f32> {
    let mut d: Vec<f32> = set
        .iter()
        .map(|s| if *s { f32::INFINITY } else { 0.0 })
        .collect();
    let diagonal = std::f32::consts::SQRT_2;
    let get = |d: &[f32], x: isize, y: isize| -> f32 {
        if x < 0 || y < 0 || x >= w as isize || y >= h as isize {
            0.0
        } else {
            d[y as usize * w + x as usize]
        }
    };
    for y in 0..h as isize {
        for x in 0..w as isize {
            let i = y as usize * w + x as usize;
            if d[i] == 0.0 {
                continue;
            }
            let v = (get(&d, x - 1, y) + 1.0)
                .min(get(&d, x, y - 1) + 1.0)
                .min(get(&d, x - 1, y - 1) + diagonal)
                .min(get(&d, x + 1, y - 1) + diagonal);
            d[i] = d[i].min(v);
        }
    }
    for y in (0..h as isize).rev() {
        for x in (0..w as isize).rev() {
            let i = y as usize * w + x as usize;
            if d[i] == 0.0 {
                continue;
            }
            let v = (get(&d, x + 1, y) + 1.0)
                .min(get(&d, x, y + 1) + 1.0)
                .min(get(&d, x + 1, y + 1) + diagonal)
                .min(get(&d, x - 1, y + 1) + diagonal);
            d[i] = d[i].min(v);
        }
    }
    d
}

fn window_max(values: &[f32], w: usize, window: [usize; 4]) -> f32 {
    let [x0, y0, x1, y1] = window;
    let mut most = 0.0f32;
    for y in y0..y1 {
        for x in x0..x1 {
            most = most.max(values[y * w + x]);
        }
    }
    most
}
