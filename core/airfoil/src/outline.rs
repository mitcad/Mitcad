// SPDX-License-Identifier: MIT
//! A section's outline: the leading and trailing edge found on a closed
//! loop, the chord between them, and the upper and lower side by the place
//! along the chord (0 at the leading edge, 1 at the trailing edge), in
//! chords. Thin airfoil theory on its camber line gives the angle without
//! lift and the moment.
//!
//! Source: Abbott and von Doenhoff, "Theory of Wing Sections" (Dover,
//! 1959): the NACA four-digit sections and thin airfoil theory.

use std::f64::consts::PI;

/// The places along the chord an outline keeps: `(1 − cos θ)/2` at equal
/// steps of θ, close together at both edges.
pub const PLACES: usize = 61;
/// Behind this place the camber line runs straight to the trailing edge: a
/// blunt or rounded edge has no camber line of its own.
const STRAIGHT_FROM: f64 = 0.97;

/// A section whose thickness before and behind its middle differs by less
/// than this share is alike on both sides.
const ALIKE: f64 = 0.02;
/// The share from which a difference in thickness tells the leading edge.
const SURE: f64 = 0.1;
/// How full ([`fullness`]) a round end is at least and at most: a half circle
/// is 0.79, a nose that runs out longer less, and one of few corners still
/// less. A sharpened end is below.
const ROUND: (f64, f64) = (0.3, 0.82);
/// How full an end cut off square is at least, also one cut 20° askew.
const SQUARE: f64 = 0.88;

/// The upper and lower side of a section.
#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    upper: Vec<f64>,
    lower: Vec<f64>,
}

/// Where a section lies in its loop's plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SectionPlace {
    /// The leading edge.
    pub leading: [f64; 2],
    /// The trailing edge (the middle of a blunt one).
    pub trailing: [f64; 2],
    /// Their distance.
    pub chord: f64,
    /// False when the section is about as thick on both sides of its middle
    /// and its ends do not tell more: which end leads cannot be told from
    /// the outline.
    pub certain: bool,
    /// Whether the trailing edge is more than half as thick as the leading
    /// one, or thicker: worth a look.
    pub blunt: bool,
    /// Whether it is as thick behind its middle as before it, as a plate or an
    /// ellipse is: its thickness does not tell which end leads.
    pub even: bool,
    /// Where the thickness does not surely tell it and one end is round and
    /// the other cut off square: whether the round one is the leading edge
    /// here. A plate's nose is round and its rear edge square, whichever way
    /// it is bent.
    pub round_leads: Option<bool>,
}

/// The place of an outline's point `i`.
pub fn place(i: usize) -> f64 {
    0.5 * (1.0 - (PI * i as f64 / (PLACES - 1) as f64).cos())
}

fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn length(a: [f64; 2]) -> f64 {
    a[0].hypot(a[1])
}

/// The loop in the frame with `from` at the origin and `to` along +x.
fn in_frame(points: &[[f64; 2]], from: [f64; 2], to: [f64; 2]) -> Vec<[f64; 2]> {
    let d = sub(to, from);
    let size = length(d).max(f64::MIN_POSITIVE);
    let (c, s) = (d[0] / size, d[1] / size);
    points
        .iter()
        .map(|&p| {
            let q = sub(p, from);
            [q[0] * c + q[1] * s, q[1] * c - q[0] * s]
        })
        .collect()
}

/// The lowest and highest y of a closed loop at x; none beside it.
fn sides_at(points: &[[f64; 2]], x: f64) -> Option<(f64, f64)> {
    let mut found: Option<(f64, f64)> = None;
    for (i, a) in points.iter().enumerate() {
        let b = points[(i + 1) % points.len()];
        if (a[0] - x) * (b[0] - x) > 0.0 {
            continue;
        }
        let ys = if a[0] == b[0] {
            [a[1], b[1]]
        } else {
            let t = (x - a[0]) / (b[0] - a[0]);
            [a[1] + t * (b[1] - a[1]); 2]
        };
        for y in ys {
            found = Some(found.map_or((y, y), |(low, high)| (low.min(y), high.max(y))));
        }
    }
    found
}

/// The point of the loop farthest from `from`, between its corners: a
/// parabola through the farthest corner and its neighbors, by the length
/// along the loop.
fn farthest(points: &[[f64; 2]], from: [f64; 2]) -> [f64; 2] {
    let n = points.len();
    let far = |p: [f64; 2]| length(sub(p, from));
    let i = (0..n)
        .max_by(|&i, &j| far(points[i]).total_cmp(&far(points[j])))
        .unwrap_or(0);
    let (a, b, c) = (points[(i + n - 1) % n], points[i], points[(i + 1) % n]);
    let (h0, h1) = (length(sub(b, a)), length(sub(c, b)));
    if h0 <= 0.0 || h1 <= 0.0 {
        return b;
    }
    // Second-order coefficients at b of a quantity known at a, b and c.
    let fit = |fa: f64, fb: f64, fc: f64| {
        let (d0, d1) = ((fb - fa) / h0, (fc - fb) / h1);
        ((d0 * h1 + d1 * h0) / (h0 + h1), (d1 - d0) / (h0 + h1))
    };
    let (slope, bend) = fit(far(a), far(b), far(c));
    if bend >= 0.0 {
        return b;
    }
    let s = (-slope / (2.0 * bend)).clamp(-h0, h1);
    let peak = [0, 1].map(|k| {
        let (slope, bend) = fit(a[k], b[k], c[k]);
        b[k] + slope * s + bend * s * s
    });
    // A round nose rises little between its corners; the corner of a blunt
    // edge is the end itself, and a parabola through it runs past the loop.
    if far(peak) > 1.002 * far(b) {
        return b;
    }
    peak
}

/// Two corners of a loop at its ends: the one farthest from the other,
/// found from the loop's middle.
fn ends(points: &[[f64; 2]]) -> ([f64; 2], [f64; 2]) {
    let far = |from: [f64; 2]| {
        points
            .iter()
            .copied()
            .max_by(|&p, &q| length(sub(p, from)).total_cmp(&length(sub(q, from))))
            .unwrap_or(from)
    };
    let n = points.len() as f64;
    let middle = [0, 1].map(|k| points.iter().map(|p| p[k]).sum::<f64>() / n);
    let mut a = far(middle);
    let mut b = far(a);
    for _ in 0..4 {
        (a, b) = (b, far(b));
    }
    (a, b)
}

/// Where a line from `from` toward larger x leaves a closed loop for the last
/// time; none when it does not cross it.
fn leaves(points: &[[f64; 2]], from: [f64; 2], slope: f64) -> Option<[f64; 2]> {
    let above = |p: [f64; 2]| p[1] - from[1] - slope * (p[0] - from[0]);
    let x = points
        .iter()
        .enumerate()
        .filter_map(|(i, &a)| {
            let b = points[(i + 1) % points.len()];
            let (at_a, at_b) = (above(a), above(b));
            ((at_a > 0.0) != (at_b > 0.0)).then(|| a[0] + (b[0] - a[0]) * at_a / (at_a - at_b))
        })
        .filter(|x| *x > from[0])
        .max_by(f64::total_cmp)?;
    Some([x, from[1] + slope * (x - from[0])])
}

/// The middle line's end at the largest x of a section `size` long that lies
/// along x, a point of that line before it, and how far before the section's
/// last point that is: half its thickness there.
///
/// A blunt edge counts by its middle and not by a corner. An edge cut square
/// to a bent plate stands askew to the chord: beside it the loop has one side
/// and the cut, whose middle is not the line's. So the line is taken from half
/// the thickness before the edge, and ends where it leaves the loop.
fn line_end(along: &[[f64; 2]], size: f64) -> Result<([f64; 2], [f64; 2], f64), String> {
    let last = along.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
    let sides = |x: f64| {
        sides_at(along, last - x * size)
            .ok_or_else(|| "the section's thin end cannot be read".to_owned())
    };
    let middle = |x: f64| sides(x).map(|(low, high)| 0.5 * (low + high));
    let (low, high) = sides(0.1)?;
    let before = (0.5 * (high - low) / size).clamp(0.01, 0.25);
    let near = [last - before * size, middle(before)?];
    let slope = (near[1] - middle(2.0 * before)?) / (before * size);
    let end = leaves(along, near, slope).unwrap_or([last, near[1] + slope * (last - near[0])]);
    Ok((end, near, before * size))
}

/// How full the end of a section at `to` is, `from` its other one: its area
/// over the last half of its thickness, by what it had as thick up to the end.
/// 1 when it is cut off square, 0.79 when it is a half circle.
fn fullness(points: &[[f64; 2]], from: [f64; 2], to: [f64; 2]) -> Option<f64> {
    const PARTS: i32 = 20;
    let along = in_frame(points, from, to);
    let (end, near, depth) = line_end(&along, length(sub(to, from))).ok()?;
    let inward = in_frame(&along, end, near);
    let thickness = |x: f64| sides_at(&inward, x).map_or(0.0, |(low, high)| high - low);
    let whole = thickness(2.0 * depth);
    let part = (0..PARTS)
        .map(|k| thickness(depth * (f64::from(k) + 0.5) / f64::from(PARTS)))
        .sum::<f64>()
        / f64::from(PARTS);
    (whole > 0.0).then(|| part / whole)
}

impl Outline {
    /// The section of a closed loop: it is thickest in its front half, the
    /// leading edge is the point farthest from the trailing one, `y` a
    /// quarter turn counterclockwise from the chord. `reversed` takes the
    /// front end as the trailing edge (a blade running backwards).
    ///
    /// The ends alone do not tell which one leads: a thin section's nose is
    /// thinner than a blunt trailing edge of a twentieth of the chord. Only a
    /// section as thick behind its middle as before it goes by its thin end.
    pub fn from_loop(
        points: &[[f64; 2]],
        reversed: bool,
    ) -> Result<(Outline, SectionPlace), String> {
        if points.len() < 8 || points.iter().flatten().any(|v| !v.is_finite()) {
            return Err("the section has too few points".to_owned());
        }
        let (a, b) = ends(points);
        let size = length(sub(b, a));
        if size <= 0.0 {
            return Err("the section has no length".to_owned());
        }
        let framed = in_frame(points, a, b);
        // How thick it is over a part of the length from each end: five places
        // from `first` on, `apart` from each other.
        let thickness = |x: f64| sides_at(&framed, x * size).map_or(0.0, |(low, high)| high - low);
        let over = |first: f64, apart: f64| {
            let places = || (0..5).map(move |k| first + apart * f64::from(k));
            let from_a: f64 = places().map(thickness).sum();
            let from_b: f64 = places().map(|x| thickness(1.0 - x)).sum();
            (from_a, from_b)
        };
        // Positive when it is thicker on the side of `a`, by the thicker one.
        let share = |(a, b): (f64, f64)| (a - b) / a.max(b).max(f64::MIN_POSITIVE);
        let ends = over(0.01, 0.02);
        let (at_ends, at_middle) = (share(ends), share(over(0.2, 0.05)));
        let alike = at_middle.abs() < ALIKE;
        let a_leads = if alike { at_ends } else { at_middle } > 0.0;
        let certain = at_middle.abs() > SURE
            || (at_ends.abs() > SURE && (alike || (at_ends > 0.0) == (at_middle > 0.0)));
        let (nose, tail) = if a_leads { ends } else { (ends.1, ends.0) };
        let blunt = tail > 0.5 * nose;
        let a_trails = a_leads == reversed;
        let (front, back) = if a_trails { (b, a) } else { (a, b) };
        let round_leads = if at_middle.abs() > SURE {
            None
        } else {
            let round = |full: f64| (ROUND.0..=ROUND.1).contains(&full);
            match (fullness(points, back, front), fullness(points, front, back)) {
                (Some(lead), Some(trail)) if round(lead) && trail >= SQUARE => Some(true),
                (Some(lead), Some(trail)) if lead >= SQUARE && round(trail) => Some(false),
                _ => None,
            }
        };
        // The trailing edge.
        let (end, ..) = line_end(&in_frame(points, front, back), size)?;
        let d = sub(back, front);
        let (c, s) = (d[0] / size, d[1] / size);
        let trailing = [
            front[0] + end[0] * c - end[1] * s,
            front[1] + end[0] * s + end[1] * c,
        ];
        let leading = farthest(points, trailing);
        let place = SectionPlace {
            leading,
            trailing,
            chord: length(sub(trailing, leading)),
            certain,
            blunt,
            even: alike,
            round_leads,
        };
        Ok((Self::on_chord(points, leading, trailing)?, place))
    }

    /// The section of a closed loop whose chord is known: `y` is a quarter
    /// turn counterclockwise from it. An airfoil's own leading edge need not
    /// be the point farthest from its trailing edge: that of NACA 2412 lies
    /// 0.16 % of the chord above it.
    pub fn on_chord(
        points: &[[f64; 2]],
        leading: [f64; 2],
        trailing: [f64; 2],
    ) -> Result<Outline, String> {
        let chord = length(sub(trailing, leading));
        if chord.is_nan() || chord <= 0.0 {
            return Err("the section has no length".to_owned());
        }
        let framed: Vec<[f64; 2]> = in_frame(points, leading, trailing)
            .iter()
            .map(|p| [p[0] / chord, p[1] / chord])
            .collect();
        let mut upper = Vec::with_capacity(PLACES);
        let mut lower = Vec::with_capacity(PLACES);
        for i in 0..PLACES {
            // Just inside the edges, where the loop has two sides.
            let (low, high) = if i == 0 {
                (0.0, 0.0)
            } else {
                sides_at(&framed, place(i).min(1.0 - 1e-6))
                    // A blunt edge stands a little askew to the chord, and one
                    // of its corners falls short of the place: a little inside
                    // it, toward the middle from either end.
                    .or_else(|| {
                        let inward = if place(i) < 0.5 { 1.0 } else { -1.0 };
                        [1e-3, 3e-3, 1e-2]
                            .iter()
                            .find_map(|d| sides_at(&framed, place(i) + inward * d))
                    })
                    .ok_or_else(|| "the section has a gap".to_owned())?
            };
            upper.push(high);
            lower.push(low);
        }
        Ok(Outline { upper, lower })
    }

    /// A NACA four-digit section: the largest camber and its place, the
    /// thickness, in chords (NACA 2412: 0.02, 0.4, 0.12), its trailing edge
    /// closed.
    pub fn naca4(camber: f64, at: f64, thickness: f64) -> Outline {
        let line = |x: f64| {
            if camber == 0.0 {
                0.0
            } else if x < at {
                camber / (at * at) * (2.0 * at * x - x * x)
            } else {
                camber / ((1.0 - at) * (1.0 - at)) * (1.0 - 2.0 * at + 2.0 * at * x - x * x)
            }
        };
        // The thickness laid across the chord, which moves a side by less
        // than a thousandth of the chord from laying it across the camber
        // line.
        let half = |x: f64| {
            5.0 * thickness
                * (0.2969 * x.sqrt() - 0.1260 * x - 0.3516 * x * x + 0.2843 * x.powi(3)
                    - 0.1036 * x.powi(4))
        };
        let sides = |sign: f64| {
            (0..PLACES)
                .map(|i| line(place(i)) + sign * half(place(i)))
                .collect()
        };
        Outline {
            upper: sides(1.0),
            lower: sides(-1.0),
        }
    }

    /// The section with its heights `times` as large: thicker and more bent
    /// by the same share, as the air across a swept line meets it.
    pub fn stretched(&self, times: f64) -> Outline {
        let side = |heights: &[f64]| heights.iter().map(|y| times * y).collect();
        Outline {
            upper: side(&self.upper),
            lower: side(&self.lower),
        }
    }

    /// The upper side by [`place`].
    pub fn upper(&self) -> &[f64] {
        &self.upper
    }

    /// The lower side by [`place`].
    pub fn lower(&self) -> &[f64] {
        &self.lower
    }

    /// The closed loop: from the trailing edge over the upper side to the
    /// leading edge and back below.
    pub fn points(&self) -> Vec<[f64; 2]> {
        let above = (0..PLACES).rev().map(|i| [place(i), self.upper[i]]);
        let below = (1..PLACES).map(|i| [place(i), self.lower[i]]);
        above.chain(below).collect()
    }

    /// The largest thickness.
    pub fn thickness(&self) -> f64 {
        self.upper
            .iter()
            .zip(&self.lower)
            .map(|(u, l)| u - l)
            .fold(0.0, f64::max)
    }

    /// Refuses in words what is no airfoil: its thickness and its camber.
    pub fn check_airfoil(&self) -> Result<(), String> {
        let thickness = self.thickness();
        if !(0.01..=0.6).contains(&thickness) {
            return Err(format!(
                "the section is {:.1} % thick, which is not an airfoil",
                100.0 * thickness
            ));
        }
        if self.camber().abs() > 0.2 {
            return Err("the section is bent too strongly for an airfoil".to_owned());
        }
        Ok(())
    }

    /// The camber line by [`place`].
    pub fn camber_line(&self) -> Vec<f64> {
        let mut line: Vec<f64> = self
            .upper
            .iter()
            .zip(&self.lower)
            .map(|(u, l)| 0.5 * (u + l))
            .collect();
        line[0] = 0.0;
        if let Some(from) = (0..PLACES).rev().find(|&i| place(i) <= STRAIGHT_FROM) {
            let (x, y) = (place(from), line[from]);
            for (i, value) in line.iter_mut().enumerate().skip(from) {
                *value = y * (1.0 - place(i)) / (1.0 - x);
            }
        }
        line
    }

    /// The largest camber, negative when the line bends down.
    pub fn camber(&self) -> f64 {
        self.camber_line().into_iter().fold(
            0.0,
            |most: f64, y| if y.abs() > most.abs() { y } else { most },
        )
    }

    /// `(1/π) ∫ dz/dx · weight(θ) dθ` over the camber line.
    fn slope_integral(&self, weight: impl Fn(f64) -> f64) -> f64 {
        let line = self.camber_line();
        let step = PI / (PLACES - 1) as f64;
        (1..PLACES)
            .map(|i| {
                let slope = (line[i] - line[i - 1]) / (place(i) - place(i - 1));
                slope * weight((i as f64 - 0.5) * step) * step / PI
            })
            .sum()
    }

    /// The angle of attack without lift, by thin airfoil theory.
    pub fn zero_lift(&self) -> f64 {
        self.slope_integral(|theta| 1.0 - theta.cos())
    }

    /// The moment about the quarter chord, positive nose up, by thin
    /// airfoil theory: the same at every angle of attack without stall.
    pub fn moment(&self) -> f64 {
        0.5 * PI * self.slope_integral(|theta| (2.0 * theta).cos() - theta.cos())
    }
}
