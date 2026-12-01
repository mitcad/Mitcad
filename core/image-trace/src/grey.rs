// SPDX-License-Identifier: MIT
//! An image's brightness and masks of its pixels.

/// An image's brightness, row by row from the top: 0 black, 1 white.
#[derive(Debug, Clone, PartialEq)]
pub struct Grey {
    pub width: usize,
    pub height: usize,
    pub values: Vec<f32>,
}

impl Grey {
    /// An image of one brightness.
    pub fn filled(width: usize, height: usize, value: f32) -> Self {
        Self {
            width,
            height,
            values: vec![value; width * height],
        }
    }

    /// The brightness of pixel `(x, y)`.
    pub fn at(&self, x: usize, y: usize) -> f32 {
        self.values[y * self.width + x]
    }

    /// The brightness at `(x, y)` with the coordinates clamped into the
    /// image (the border repeated).
    pub fn clamped(&self, x: isize, y: isize) -> f32 {
        let x = x.clamp(0, self.width as isize - 1) as usize;
        let y = y.clamp(0, self.height as isize - 1) as usize;
        self.at(x, y)
    }

    /// The part `[x0, x0 + width) × [y0, y0 + height)` (clamped into the
    /// image).
    pub fn crop(&self, x0: usize, y0: usize, width: usize, height: usize) -> Self {
        let x0 = x0.min(self.width);
        let y0 = y0.min(self.height);
        let width = width.min(self.width - x0);
        let height = height.min(self.height - y0);
        let mut values = Vec::with_capacity(width * height);
        for y in y0..y0 + height {
            values
                .extend_from_slice(&self.values[y * self.width + x0..y * self.width + x0 + width]);
        }
        Self {
            width,
            height,
            values,
        }
    }

    /// The image smaller by a whole `factor` (each new pixel the mean of a
    /// `factor × factor` block; a partial block at the right or bottom of
    /// what it covers).
    pub fn shrunk(&self, factor: usize) -> Self {
        if factor <= 1 {
            return self.clone();
        }
        let width = self.width.div_ceil(factor);
        let height = self.height.div_ceil(factor);
        let mut values = vec![0.0f32; width * height];
        for y in 0..height {
            for x in 0..width {
                let (mut sum, mut n) = (0.0f32, 0.0f32);
                for yy in y * factor..((y + 1) * factor).min(self.height) {
                    for xx in x * factor..((x + 1) * factor).min(self.width) {
                        sum += self.at(xx, yy);
                        n += 1.0;
                    }
                }
                values[y * width + x] = sum / n.max(1.0);
            }
        }
        Self {
            width,
            height,
            values,
        }
    }

    /// The image smoothed by a Gaussian of `sigma` pixels (separable, the
    /// border repeated).
    pub fn blurred(&self, sigma: f32) -> Self {
        if sigma <= 0.0 || self.values.is_empty() {
            return self.clone();
        }
        let radius = (3.0 * sigma).ceil() as isize;
        let mut kernel: Vec<f32> = (-radius..=radius)
            .map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp())
            .collect();
        let sum: f32 = kernel.iter().sum();
        for k in &mut kernel {
            *k /= sum;
        }
        let (w, h) = (self.width as isize, self.height as isize);
        let mut across = vec![0.0f32; self.values.len()];
        for y in 0..h {
            let row = &self.values[(y * w) as usize..((y + 1) * w) as usize];
            for x in 0..w {
                let mut v = 0.0;
                for (k, weight) in kernel.iter().enumerate() {
                    let xx = (x + k as isize - radius).clamp(0, w - 1);
                    v += weight * row[xx as usize];
                }
                across[(y * w + x) as usize] = v;
            }
        }
        let mut values = vec![0.0f32; self.values.len()];
        for y in 0..h {
            for x in 0..w {
                let mut v = 0.0;
                for (k, weight) in kernel.iter().enumerate() {
                    let yy = (y + k as isize - radius).clamp(0, h - 1);
                    v += weight * across[(yy * w + x) as usize];
                }
                values[(y * w + x) as usize] = v;
            }
        }
        Self {
            width: self.width,
            height: self.height,
            values,
        }
    }
}

/// Some pixels of an image, row by row from the top.
#[derive(Debug, Clone, PartialEq)]
pub struct Mask {
    pub width: usize,
    pub height: usize,
    pub set: Vec<bool>,
}

impl Mask {
    pub fn empty(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            set: vec![false; width * height],
        }
    }

    pub fn full(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            set: vec![true; width * height],
        }
    }

    pub fn get(&self, x: usize, y: usize) -> bool {
        self.set[y * self.width + x]
    }

    /// Whether the pixel holding the place `p` (pixel coordinates) is set;
    /// false outside the image.
    pub fn contains(&self, p: [f64; 2]) -> bool {
        if p[0].is_nan() || p[1].is_nan() || p[0] < 0.0 || p[1] < 0.0 {
            return false;
        }
        let (x, y) = (p[0] as usize, p[1] as usize);
        x < self.width && y < self.height && self.get(x, y)
    }

    pub fn count(&self) -> usize {
        self.set.iter().filter(|s| **s).count()
    }

    /// The pixels whose centres lie inside the polygon (even-odd).
    pub fn polygon(width: usize, height: usize, corners: &[[f64; 2]]) -> Self {
        let mut mask = Self::empty(width, height);
        if corners.len() < 3 {
            return mask;
        }
        for y in 0..height {
            let cy = y as f64 + 0.5;
            // Where the row's centre line crosses the polygon's sides.
            let mut crossings: Vec<f64> = Vec::new();
            for (i, a) in corners.iter().enumerate() {
                let b = corners[(i + 1) % corners.len()];
                if (a[1] <= cy) != (b[1] <= cy) {
                    crossings.push(a[0] + (cy - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
                }
            }
            crossings.sort_by(f64::total_cmp);
            for pair in crossings.chunks(2) {
                if let [from, to] = pair {
                    let first = (from - 0.5).ceil().max(0.0) as usize;
                    let last = (to - 0.5).floor();
                    if last < 0.0 {
                        continue;
                    }
                    let last = (last as usize).min(width.saturating_sub(1));
                    for x in first..=last {
                        if x < width {
                            mask.set[y * width + x] = true;
                        }
                    }
                }
            }
        }
        mask
    }

    /// The pixels whose centres lie within `radius` of the polyline (a
    /// brush stroke of width `2 radius` with round ends).
    pub fn stroke(width: usize, height: usize, line: &[[f64; 2]], radius: f64) -> Self {
        let mut mask = Self::empty(width, height);
        mask.add_stroke(line, radius);
        mask
    }

    /// Adds the pixels within `radius` of the polyline.
    pub fn add_stroke(&mut self, line: &[[f64; 2]], radius: f64) {
        if line.is_empty() || radius.is_nan() || radius <= 0.0 {
            return;
        }
        let pieces: Vec<([f64; 2], [f64; 2])> = if line.len() == 1 {
            vec![(line[0], line[0])]
        } else {
            line.windows(2).map(|w| (w[0], w[1])).collect()
        };
        for (a, b) in pieces {
            let x0 = (a[0].min(b[0]) - radius - 1.0).floor().max(0.0) as usize;
            let y0 = (a[1].min(b[1]) - radius - 1.0).floor().max(0.0) as usize;
            let x1 = ((a[0].max(b[0]) + radius + 1.0).ceil().max(0.0) as usize).min(self.width);
            let y1 = ((a[1].max(b[1]) + radius + 1.0).ceil().max(0.0) as usize).min(self.height);
            for y in y0..y1 {
                for x in x0..x1 {
                    let p = [x as f64 + 0.5, y as f64 + 0.5];
                    if segment_distance(p, a, b) <= radius {
                        self.set[y * self.width + x] = true;
                    }
                }
            }
        }
    }

    /// The set pixels' bounding box `[x0, y0, x1, y1)`, None when empty.
    pub fn bounds(&self) -> Option<[usize; 4]> {
        let mut b: Option<[usize; 4]> = None;
        for y in 0..self.height {
            for x in 0..self.width {
                if self.get(x, y) {
                    b = Some(match b {
                        None => [x, y, x + 1, y + 1],
                        Some([a, c, d, e]) => [a.min(x), c.min(y), d.max(x + 1), e.max(y + 1)],
                    });
                }
            }
        }
        b
    }

    /// The part `[x0, x0 + width) × [y0, y0 + height)`, as [`Grey::crop`].
    pub fn crop(&self, x0: usize, y0: usize, width: usize, height: usize) -> Self {
        let x0 = x0.min(self.width);
        let y0 = y0.min(self.height);
        let width = width.min(self.width - x0);
        let height = height.min(self.height - y0);
        let mut set = Vec::with_capacity(width * height);
        for y in y0..y0 + height {
            set.extend_from_slice(&self.set[y * self.width + x0..y * self.width + x0 + width]);
        }
        Self { width, height, set }
    }
}

/// The distance of `p` from the segment `a`–`b`.
pub fn segment_distance(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let len2 = d[0] * d[0] + d[1] * d[1];
    let t = if len2 > 0.0 {
        (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let q = [a[0] + t * d[0], a[1] + t * d[1]];
    (p[0] - q[0]).hypot(p[1] - q[1])
}
