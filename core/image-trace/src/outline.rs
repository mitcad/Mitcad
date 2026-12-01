// SPDX-License-Identifier: MIT
//! The outlines of a drawing's ink at a brightness level: the level by
//! Otsu (1979) unless given, the ink the darker side unless the darker
//! side is most of the image (a light drawing on a dark ground), and the
//! outlines by marching squares between the pixels' centres, each a
//! closed loop at sub-pixel places (the image's border counts as paper, so
//! ink that runs off the image is closed along it).

use std::collections::HashMap;

use crate::grey::{Grey, Mask};
use crate::path::Path;

/// Otsu's level: the brightness that splits the image's histogram into
/// the two classes of the largest variance between them.
pub fn otsu(grey: &Grey) -> f32 {
    const BINS: usize = 256;
    let mut histogram = [0u64; BINS];
    for v in &grey.values {
        let bin = (v.clamp(0.0, 1.0) * (BINS - 1) as f32).round() as usize;
        histogram[bin] += 1;
    }
    let total: u64 = histogram.iter().sum();
    if total == 0 {
        return 0.5;
    }
    let sum: f64 = histogram
        .iter()
        .enumerate()
        .map(|(i, n)| i as f64 * *n as f64)
        .sum();
    let (mut below, mut below_sum) = (0u64, 0.0f64);
    // The best split, and the last split as good: the bins between two
    // classes that hold no pixels all split them alike (a drawing of two
    // brightnesses only), and the level is the middle of those.
    let (mut best, mut first, mut last) = (-1.0f64, BINS / 2, BINS / 2);
    for (i, n) in histogram.iter().enumerate() {
        below += n;
        below_sum += i as f64 * *n as f64;
        if below == 0 || below == total {
            continue;
        }
        let above = total - below;
        let mean_below = below_sum / below as f64;
        let mean_above = (sum - below_sum) / above as f64;
        let between = below as f64 * above as f64 * (mean_below - mean_above).powi(2);
        if between > best * (1.0 + 1e-12) {
            best = between;
            first = i;
            last = i;
        } else if between >= best * (1.0 - 1e-12) {
            last = i;
        }
    }
    // Between the last bin of the dark class and the first of the light.
    let level = (first + last) as f32 / 2.0;
    (level + 0.5) / (BINS - 1) as f32
}

/// Whether the ink is the darker side of `level`: unless the darker
/// pixels are more than the lighter ones.
pub fn dark_ink(grey: &Grey, level: f32) -> bool {
    let darker = grey.values.iter().filter(|v| **v < level).count();
    darker * 2 <= grey.values.len()
}

/// The ink's pixels at `level`.
pub fn ink(grey: &Grey, level: f32, dark: bool) -> Mask {
    Mask {
        width: grey.width,
        height: grey.height,
        set: grey
            .values
            .iter()
            .map(|v| if dark { *v < level } else { *v >= level })
            .collect(),
    }
}

/// The ink's outlines at `level` as closed loops (see the module docs).
pub fn outlines(grey: &Grey, level: f32, dark: bool) -> Vec<Path> {
    let (w, h) = (grey.width as isize, grey.height as isize);
    // Ink below zero; the samples beyond the border are paper.
    let paper = 1.0f32;
    let sample = |x: isize, y: isize| -> f32 {
        if x < 0 || y < 0 || x >= w || y >= h {
            paper
        } else {
            let v = grey.at(x as usize, y as usize) - level;
            // Exactly the level counts as paper, so no sample is zero.
            let v = if v == 0.0 { 1e-6 } else { v };
            if dark { v } else { -v }
        }
    };
    let place = |x: isize, y: isize| -> [f64; 2] { [x as f64 + 0.5, y as f64 + 0.5] };
    // A crossing by the grid edge it lies on: from sample (x, y) to the
    // right (`false`) or down (`true`).
    let key = |x: isize, y: isize, down: bool| -> u64 {
        let x = (x + 1) as u64;
        let y = (y + 1) as u64;
        ((y * (w as u64 + 3) + x) << 1) | u64::from(down)
    };
    let crossing = |x0: isize, y0: isize, x1: isize, y1: isize| -> [f64; 2] {
        let (a, b) = (sample(x0, y0), sample(x1, y1));
        let t = f64::from(a / (a - b));
        let (p, q) = (place(x0, y0), place(x1, y1));
        [
            (p[0] + t * (q[0] - p[0])).clamp(0.0, w as f64),
            (p[1] + t * (q[1] - p[1])).clamp(0.0, h as f64),
        ]
    };
    let mut points: HashMap<u64, [f64; 2]> = HashMap::new();
    // Each crossing's two segments (the other crossing of each).
    let mut links: HashMap<u64, Vec<u64>> = HashMap::new();
    let mut add = |a: u64, b: u64| {
        links.entry(a).or_default().push(b);
        links.entry(b).or_default().push(a);
    };
    for y in -1..h {
        for x in -1..w {
            let corners = [
                sample(x, y),
                sample(x + 1, y),
                sample(x + 1, y + 1),
                sample(x, y + 1),
            ];
            let inside: Vec<bool> = corners.iter().map(|v| *v < 0.0).collect();
            if inside.iter().all(|i| *i) || inside.iter().all(|i| !*i) {
                continue;
            }
            // The cell's sides: top, right, bottom, left.
            let sides = [
                (key(x, y, false), (x, y, x + 1, y)),
                (key(x + 1, y, true), (x + 1, y, x + 1, y + 1)),
                (key(x, y + 1, false), (x, y + 1, x + 1, y + 1)),
                (key(x, y, true), (x, y, x, y + 1)),
            ];
            let crossed: Vec<usize> = (0..4)
                .filter(|&k| inside[k] != inside[(k + 1) % 4])
                .collect();
            for &k in &crossed {
                let (id, (x0, y0, x1, y1)) = sides[k];
                points.entry(id).or_insert_with(|| crossing(x0, y0, x1, y1));
            }
            if crossed.len() == 2 {
                add(sides[crossed[0]].0, sides[crossed[1]].0);
            } else {
                // A saddle: the centre's mean decides whether the ink's
                // two corners join across the cell.
                let centre = corners.iter().sum::<f32>() / 4.0;
                let ink_joins = centre < 0.0;
                // Corner k lies between side k - 1 (before) and side k.
                let pair = if inside[0] == ink_joins {
                    // Cut off corners 1 and 3: sides 0-1 and 2-3.
                    [(0, 1), (2, 3)]
                } else {
                    // Cut off corners 0 and 2: sides 3-0 and 1-2.
                    [(3, 0), (1, 2)]
                };
                for (a, b) in pair {
                    add(sides[a].0, sides[b].0);
                }
            }
        }
    }
    // The segments linked into loops.
    let mut used: std::collections::HashSet<u64> = std::collections::HashSet::new();
    let mut loops: Vec<Path> = Vec::new();
    let mut starts: Vec<u64> = links.keys().copied().collect();
    starts.sort_unstable();
    for start in starts {
        if used.contains(&start) {
            continue;
        }
        let mut chain = vec![points[&start]];
        used.insert(start);
        let (mut previous, mut current) = (start, links[&start][0]);
        while current != start && used.insert(current) {
            chain.push(points[&current]);
            let next = links[&current]
                .iter()
                .copied()
                .find(|&n| n != previous)
                .unwrap_or(start);
            previous = current;
            current = next;
        }
        if chain.len() >= 3 {
            loops.push(Path::closed(chain).without_repeats(1e-9));
        }
    }
    loops
}
