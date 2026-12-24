// SPDX-License-Identifier: MIT
//! The pumps and the built impellers of the tests.

use std::f64::consts::{PI, TAU};

use mitcad_pump::{BladeEdge, Body, Casing, Impeller, Liquid, Pump, Ring};

/// A blade edge from millimetres and degrees.
pub fn edge(diameter: f64, width: f64, angle: f64, thickness: f64) -> BladeEdge {
    BladeEdge {
        diameter: diameter * 1e-3,
        width: width * 1e-3,
        angle: angle.to_radians(),
        thickness: thickness * 1e-3,
    }
}

pub fn rpm(value: f64) -> f64 {
    value * PI / 30.0
}

/// Pump A: the oil pump of Zhang and Li, Physics of Fluids 35 (2023)
/// 077104, tables 1 and 2, known completely. The blades' thickness at the
/// inlet is not given and taken as at the outlet; the sand roughness is
/// 4.2 Ra as there.
pub fn pump_a(viscosity: f64, density: f64) -> Pump {
    let ring = Ring {
        diameter: 0.1,
        gap: 0.25e-3,
        length: 0.015,
    };
    Pump {
        impeller: Impeller {
            blades: 5,
            inlet: edge(62.0, 16.0, 25.0, 5.0),
            outlet: edge(213.0, 7.5, 30.0, 5.0),
            eye_diameter: 0.065,
            hub_diameter: 0.0,
            blade_length: None,
            blade_start: None,
        },
        omega: rpm(2950.0),
        liquid: Liquid {
            density,
            viscosity: viscosity * 1e-6,
        },
        front_ring: ring,
        rear_ring: Some(ring),
        roughness: 4.2 * 25e-6,
        outer_roughness: 4.2 * 6.3e-6,
        side_gap: 0.007,
        casing: Some(Casing {
            throat_area: 6.42e-4,
            base_diameter: 0.24,
            width: 0.016,
            tongue_angle: 36f64.to_radians(),
            nozzle_length: 0.25,
            nozzle_diameter: 0.06,
        }),
    }
}

/// An impeller to build in millimetres and degrees.
#[derive(Clone, Copy, Debug)]
pub struct Built {
    pub blades: usize,
    pub inlet: [f64; 3],
    pub outlet: [f64; 3],
    pub thickness: f64,
    /// Without a shroud.
    pub open: bool,
    /// Counter-clockwise blades (+1) or clockwise ones (−1) as the radius
    /// grows, seen from +Z.
    pub hand: f64,
    pub eye: f64,
    /// How much further out the blades begin at the shroud than at the
    /// hub.
    pub slant: f64,
    /// The first blade turned by this share of the pitch.
    pub odd: f64,
    /// Every second blade begins halfway.
    pub splitters: bool,
}

impl Built {
    /// Diameter, width and angle at the inlet and the outlet.
    pub fn new(blades: usize, inlet: [f64; 3], outlet: [f64; 3], thickness: f64) -> Self {
        Self {
            blades,
            inlet,
            outlet,
            thickness,
            open: false,
            hand: 1.0,
            eye: 1.02 * inlet[0],
            slant: 0.0,
            odd: 0.0,
            splitters: false,
        }
    }

    /// The channel's height over the hub plate's plane z = 0.
    fn height(&self, radius: f64) -> f64 {
        let (r1, r2) = (self.inlet[0] / 2.0, self.outlet[0] / 2.0);
        let share = (radius.max(0.8 * r1) - r1) / (r2 - r1);
        self.inlet[1] + (self.outlet[1] - self.inlet[1]) * share
    }

    /// Its bodies: the hub plate with its nose and bore, the shroud with
    /// its neck, and the blades, reaching into both plates.
    pub fn bodies(&self) -> Vec<Body> {
        let r2 = self.outlet[0] / 2.0;
        let mut out = vec![revolved(&[
            (6.0, -6.0),
            (r2, -6.0),
            (r2, 0.0),
            (10.0, 0.0),
            (10.0, 3.0),
            (6.0, 3.0),
        ])];
        if !self.open {
            let eye = self.eye / 2.0;
            let wall = self.height(eye);
            out.push(revolved(&[
                (eye, wall),
                (r2, self.outlet[1]),
                (r2, self.outlet[1] + 4.0),
                (eye + 6.0, wall + 4.0),
                (eye + 6.0, wall + 20.0),
                (eye, wall + 20.0),
            ]));
        }
        let layers = if self.slant > 0.0 { 12 } else { 1 };
        for blade in 0..self.blades {
            for layer in 0..layers {
                out.push(self.blade(blade, layer, layers));
            }
        }
        out
    }

    /// One layer of a blade of even thickness, its angle changing evenly
    /// over the radius, its inlet edge rounded, cut off at the outlet
    /// diameter.
    fn blade(&self, blade: usize, layer: usize, layers: usize) -> Body {
        let half = self.thickness / 2.0;
        let r2 = self.outlet[0] / 2.0;
        // The blade is as given at this radius.
        let given = self.inlet[0] / 2.0 + half;
        let share = (layer as f64 + 0.5) / layers as f64;
        let begin = if self.splitters && blade % 2 == 1 {
            0.5 * (given + r2)
        } else {
            given + self.slant * (share - 0.5)
        };
        let angle_at = |r: f64| {
            let part = (r - given) / (r2 - given);
            (self.inlet[2] + (self.outlet[2] - self.inlet[2]) * part).to_radians()
        };
        // The centre line with its direction, from inside every begin.
        const STEPS: usize = 600;
        let (from, to) = (0.7 * given, 1.06 * r2);
        let step = (to - from) / STEPS as f64;
        let turn = |r: f64| 1.0 / (r * angle_at(r).tan());
        let odd = if blade == 0 { self.odd } else { 0.0 };
        let mut theta = TAU * (blade as f64 + odd) / self.blades as f64;
        let mut line = Vec::new();
        for i in 0..=STEPS {
            let r = from + step * i as f64;
            if i > 0 {
                theta += self.hand * 0.5 * (turn(r) + turn(r - step)) * step;
            }
            if r >= begin {
                let (s, c) = theta.sin_cos();
                let along = angle_at(r);
                // Unit vectors: outward and around with the hand.
                let (radial, around) = (along.sin(), self.hand * along.cos());
                let t = [radial * c - around * s, radial * s + around * c];
                line.push(([r * c, r * s], t));
            }
        }
        // Each side to the outlet diameter, to as many points.
        let side = |sign: f64| -> Vec<[f64; 2]> {
            let mut points: Vec<[f64; 2]> = Vec::new();
            for (p, t) in &line {
                let q = [p[0] - sign * half * t[1], p[1] + sign * half * t[0]];
                if q[0].hypot(q[1]) > r2 {
                    if let Some(last) = points.last().copied() {
                        let (a, b) = (last[0].hypot(last[1]), q[0].hypot(q[1]));
                        let s = (r2 - a) / (b - a);
                        points.push([
                            last[0] + s * (q[0] - last[0]),
                            last[1] + s * (q[1] - last[1]),
                        ]);
                    }
                    break;
                }
                points.push(q);
            }
            const POINTS: usize = 60;
            (0..POINTS)
                .map(|i| {
                    let place = i as f64 / (POINTS - 1) as f64 * (points.len() - 1) as f64;
                    let k = (place as usize).min(points.len() - 2);
                    let s = place - k as f64;
                    [0, 1].map(|j| points[k][j] + s * (points[k + 1][j] - points[k][j]))
                })
                .collect()
        };
        // Around: the left side inward, the rounded edge, the right outward.
        let (p, t) = line[0];
        let mut ring: Vec<[f64; 2]> = side(1.0).into_iter().rev().collect();
        for i in 1..8 {
            let (s, c) = (PI * f64::from(i) / 8.0).sin_cos();
            ring.push([
                p[0] + half * (-c * t[1] - s * t[0]),
                p[1] + half * (c * t[0] - s * t[1]),
            ]);
        }
        ring.extend(side(-1.0));
        let (low, high) = (
            layer as f64 / layers as f64,
            (layer + 1) as f64 / layers as f64,
        );
        let mut points = Vec::new();
        for q in &ring {
            let height = self.height(q[0].hypot(q[1]));
            let bottom = if layer == 0 {
                -1.5
            } else {
                height * low - 0.02
            };
            let into_shroud = layer + 1 == layers && !self.open;
            let top = height * high + if into_shroud { 1.5 } else { 0.0 };
            points.push([q[0], q[1], bottom]);
            points.push([q[0], q[1], top]);
        }
        let n = ring.len() as u32;
        let mut triangles = Vec::new();
        for i in 0..n {
            let j = (i + 1) % n;
            triangles.push([2 * i, 2 * j, 2 * j + 1]);
            triangles.push([2 * i, 2 * j + 1, 2 * i + 1]);
        }
        // The caps as strips between the two sides.
        for i in 0..n / 2 {
            let j = n - 1 - i;
            if j - i < 2 {
                break;
            }
            let mut quad = vec![[i, i + 1, j]];
            if i + 1 != j - 1 {
                quad.push([i + 1, j - 1, j]);
            }
            for [a, b, c] in quad {
                triangles.push([2 * a + 1, 2 * b + 1, 2 * c + 1]);
                triangles.push([2 * a, 2 * c, 2 * b]);
            }
        }
        Body { points, triangles }
    }
}

/// A ring of a section (radius, height) turned about Z.
fn revolved(section: &[(f64, f64)]) -> Body {
    const AROUND: u32 = 360;
    let m = section.len() as u32;
    let mut points = Vec::new();
    for i in 0..AROUND {
        let (s, c) = (TAU * f64::from(i) / f64::from(AROUND)).sin_cos();
        points.extend(section.iter().map(|(r, z)| [r * c, r * s, *z]));
    }
    let mut triangles = Vec::new();
    for i in 0..AROUND {
        let j = (i + 1) % AROUND;
        for k in 0..m {
            let l = (k + 1) % m;
            triangles.push([i * m + k, j * m + k, j * m + l]);
            triangles.push([i * m + k, j * m + l, i * m + l]);
        }
    }
    Body { points, triangles }
}
