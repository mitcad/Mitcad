// SPDX-License-Identifier: MIT
//! A traced path: points in the image's pixels, open or closed.

use crate::grey::Mask;

/// Points in pixel coordinates; a closed path runs on from its last point
/// to its first (which is not repeated).
#[derive(Debug, Clone, PartialEq)]
pub struct Path {
    pub points: Vec<[f64; 2]>,
    pub closed: bool,
}

impl Path {
    pub fn open(points: Vec<[f64; 2]>) -> Self {
        Self {
            points,
            closed: false,
        }
    }

    pub fn closed(points: Vec<[f64; 2]>) -> Self {
        Self {
            points,
            closed: true,
        }
    }

    /// Its length, the closing piece included.
    pub fn length(&self) -> f64 {
        let mut length: f64 = self.points.windows(2).map(|w| distance(w[0], w[1])).sum();
        if self.closed && self.points.len() > 2 {
            length += distance(self.points[self.points.len() - 1], self.points[0]);
        }
        length
    }

    /// The larger side of its bounding box.
    pub fn extent(&self) -> f64 {
        let Some(first) = self.points.first() else {
            return 0.0;
        };
        let mut lo = *first;
        let mut hi = *first;
        for p in &self.points {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        (hi[0] - lo[0]).max(hi[1] - lo[1])
    }

    /// Whether it is smaller than `least` pixels: a loop whose bounding
    /// box is smaller on both sides, an open path shorter.
    pub fn smaller_than(&self, least: f64) -> bool {
        if self.closed {
            self.extent() < least
        } else {
            self.length() < least
        }
    }

    /// Points closer than `gap` to the one before left out (a closed
    /// path's last one also against its first).
    pub fn without_repeats(mut self, gap: f64) -> Self {
        let mut kept: Vec<[f64; 2]> = Vec::with_capacity(self.points.len());
        for p in self.points {
            if kept.last().is_none_or(|q| distance(*q, p) > gap) {
                kept.push(p);
            }
        }
        if self.closed && kept.len() > 1 && distance(kept[0], kept[kept.len() - 1]) <= gap {
            kept.pop();
        }
        self.points = kept;
        self
    }

    /// Smoothed `rounds` times by the weights 1, 2, 1 (the ends of an open
    /// path stay): pixel steps become slopes.
    pub fn smoothed(mut self, rounds: usize) -> Self {
        let n = self.points.len();
        if n < 3 {
            return self;
        }
        for _ in 0..rounds {
            let p = self.points.clone();
            for i in 0..n {
                let (before, after) = if self.closed {
                    ((i + n - 1) % n, (i + 1) % n)
                } else if i == 0 || i + 1 == n {
                    continue;
                } else {
                    (i - 1, i + 1)
                };
                let (a, b, c) = (p[before], p[i], p[after]);
                self.points[i] = [
                    0.25 * a[0] + 0.5 * b[0] + 0.25 * c[0],
                    0.25 * a[1] + 0.5 * b[1] + 0.25 * c[1],
                ];
            }
        }
        self
    }

    /// Moved by `offset` (pixels of a cropped image back into the whole).
    pub fn moved(mut self, offset: [f64; 2]) -> Self {
        for p in &mut self.points {
            p[0] += offset[0];
            p[1] += offset[1];
        }
        self
    }

    /// The parts inside the mask: itself when it lies inside whole, else
    /// each run of points inside as an open path (a closed path's run
    /// across its start joined).
    pub fn inside(self, mask: &Mask) -> Vec<Path> {
        let inside: Vec<bool> = self.points.iter().map(|p| mask.contains(*p)).collect();
        if inside.iter().all(|i| *i) {
            return vec![self];
        }
        let n = self.points.len();
        // Start after a point outside, so that a closed path's run across
        // its start stays one run.
        let start = if self.closed {
            (0..n).find(|i| !inside[*i]).map_or(0, |i| (i + 1) % n)
        } else {
            0
        };
        let mut runs: Vec<Path> = Vec::new();
        let mut run: Vec<[f64; 2]> = Vec::new();
        for k in 0..n {
            let i = (start + k) % n;
            if inside[i] {
                run.push(self.points[i]);
            } else if !run.is_empty() {
                runs.push(Path::open(std::mem::take(&mut run)));
            }
        }
        if !run.is_empty() {
            runs.push(Path::open(run));
        }
        runs.retain(|r| r.points.len() >= 2);
        runs
    }
}

pub fn distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
