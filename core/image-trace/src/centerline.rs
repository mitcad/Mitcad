// SPDX-License-Identifier: MIT
//! The middle lines of thin ink strokes: the ink thinned to lines one
//! pixel wide by the method of Zhang and Suen (1984), and thin lines of
//! pixels (these and edges) linked into chains between their ends and
//! where they branch.

use crate::grey::Mask;
use crate::path::Path;

/// The ink thinned to lines one pixel wide (Zhang and Suen's two
/// sub-iterations until nothing changes).
pub fn thin(ink: &Mask) -> Mask {
    let (w, h) = (ink.width, ink.height);
    let mut set = ink.set.clone();
    let get = |set: &[bool], x: isize, y: isize| -> bool {
        x >= 0 && y >= 0 && x < w as isize && y < h as isize && set[y as usize * w + x as usize]
    };
    // The set pixels, the only ones each pass looks at.
    let mut live: Vec<usize> = (0..w * h).filter(|&i| set[i]).collect();
    loop {
        let mut changed = false;
        for pass in 0..2 {
            let mut remove: Vec<usize> = Vec::new();
            for &i in &live {
                let (x, y) = ((i % w) as isize, (i / w) as isize);
                // P2 to P9: north, then clockwise.
                let n = [
                    get(&set, x, y - 1),
                    get(&set, x + 1, y - 1),
                    get(&set, x + 1, y),
                    get(&set, x + 1, y + 1),
                    get(&set, x, y + 1),
                    get(&set, x - 1, y + 1),
                    get(&set, x - 1, y),
                    get(&set, x - 1, y - 1),
                ];
                let b = n.iter().filter(|v| **v).count();
                if !(2..=6).contains(&b) {
                    continue;
                }
                let a = (0..8).filter(|&k| !n[k] && n[(k + 1) % 8]).count();
                if a != 1 {
                    continue;
                }
                let (p2, p4, p6, p8) = (n[0], n[2], n[4], n[6]);
                let keep = if pass == 0 {
                    (p2 && p4 && p6) || (p4 && p6 && p8)
                } else {
                    (p2 && p4 && p8) || (p2 && p6 && p8)
                };
                if !keep {
                    remove.push(i);
                }
            }
            changed |= !remove.is_empty();
            for i in remove {
                set[i] = false;
            }
            live.retain(|&i| set[i]);
        }
        if !changed {
            break;
        }
    }
    Mask {
        width: w,
        height: h,
        set,
    }
}

/// The neighbours of pixel `i` among the set pixels, by mixed adjacency:
/// a diagonal neighbour counts only when neither pixel beside both is set,
/// so that a step in a thin line is no branch.
fn neighbours(set: &[bool], w: usize, h: usize, i: usize) -> Vec<usize> {
    let (x, y) = ((i % w) as isize, (i / w) as isize);
    let on = |dx: isize, dy: isize| -> bool {
        let (nx, ny) = (x + dx, y + dy);
        nx >= 0
            && ny >= 0
            && nx < w as isize
            && ny < h as isize
            && set[ny as usize * w + nx as usize]
    };
    let mut found = Vec::new();
    for (dx, dy) in [
        (1, 0),
        (1, 1),
        (0, 1),
        (-1, 1),
        (-1, 0),
        (-1, -1),
        (0, -1),
        (1, -1),
    ] {
        if !on(dx, dy) {
            continue;
        }
        if dx != 0 && dy != 0 && (on(dx, 0) || on(0, dy)) {
            continue;
        }
        found.push(((y + dy) as usize) * w + (x + dx) as usize);
    }
    found
}

/// Thin lines of pixels linked into chains: from each end or branch
/// pixel along the line to the next, and the loops without either as
/// closed chains. Branch pixels end every chain that meets there.
pub fn chains(set: &[bool], w: usize, h: usize) -> Vec<(Vec<usize>, bool)> {
    let pixels: Vec<usize> = (0..w * h).filter(|&i| set[i]).collect();
    let near: std::collections::HashMap<usize, Vec<usize>> = pixels
        .iter()
        .map(|&i| (i, neighbours(set, w, h, i)))
        .collect();
    let node = |i: usize| near[&i].len() != 2;
    let mut visited: std::collections::HashSet<usize> = std::collections::HashSet::new();
    let mut found: Vec<(Vec<usize>, bool)> = Vec::new();
    for &start in &pixels {
        if !node(start) {
            continue;
        }
        for &first in &near[&start] {
            if node(first) {
                // Two branch or end pixels side by side.
                if start < first {
                    found.push((vec![start, first], false));
                }
                continue;
            }
            if visited.contains(&first) {
                continue;
            }
            let mut chain = vec![start, first];
            let (mut previous, mut current) = (start, first);
            visited.insert(first);
            loop {
                let next = near[&current].iter().copied().find(|&n| n != previous);
                let Some(next) = next else { break };
                chain.push(next);
                if node(next) {
                    break;
                }
                if !visited.insert(next) {
                    break;
                }
                previous = current;
                current = next;
            }
            found.push((chain, false));
        }
    }
    // Loops: every pixel with two neighbours, none visited yet.
    for &start in &pixels {
        if node(start) || visited.contains(&start) {
            continue;
        }
        let mut chain = vec![start];
        visited.insert(start);
        let (mut previous, mut current) = (start, near[&start][0]);
        while current != start && visited.insert(current) {
            chain.push(current);
            let next = near[&current].iter().copied().find(|&n| n != previous);
            let Some(next) = next else { break };
            previous = current;
            current = next;
        }
        if chain.len() >= 3 {
            found.push((chain, true));
        }
    }
    found
}

/// The middle lines of the ink as paths at the pixels' centres, smoothed
/// twice.
pub fn paths(ink: &Mask) -> Vec<Path> {
    let thin = thin(ink);
    chains(&thin.set, thin.width, thin.height)
        .into_iter()
        .map(|(pixels, closed)| {
            let points = pixels
                .iter()
                .map(|&i| [(i % thin.width) as f64 + 0.5, (i / thin.width) as f64 + 0.5])
                .collect();
            Path { points, closed }.smoothed(2)
        })
        .collect()
}
