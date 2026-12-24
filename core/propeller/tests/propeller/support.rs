// SPDX-License-Identifier: MIT
//! What the tests share: air, simple section data, a plain propeller, and a
//! modelled one as triangles.

use std::f64::consts::PI;

use mitcad_airfoil::polar::{Curve, Point, Polar};
use mitcad_airfoil::{Air, Outline, estimate};
use mitcad_propeller::{Rotor, Station};
use mitcad_vec3::Vec3;

pub fn air() -> Air {
    Air::at(0.0, 15.0).expect("air")
}

/// Revolutions per minute in rad/s.
pub fn rpm(value: f64) -> f64 {
    value * 2.0 * PI / 60.0
}

/// Section data at one Reynolds number from (degrees, lift, drag).
pub fn table(reynolds: f64, rows: &[(f64, f64, f64)], aspect: f64) -> Polar {
    let points: Vec<Point> = rows
        .iter()
        .map(|&(degrees, cl, cd)| Point {
            alpha: degrees.to_radians(),
            cl,
            cd,
            cm: 0.0,
        })
        .collect();
    let curve = Curve::from_points(&points, aspect).expect("a curve");
    Polar::new(vec![(reynolds, curve)], (0.0, f64::INFINITY)).expect("a polar")
}

/// A propeller of one section with its chord and twist by the radius (m).
pub fn rotor(
    blades: usize,
    hub: f64,
    radius: f64,
    chord: impl Fn(f64) -> f64,
    twist: impl Fn(f64) -> f64,
    section: Polar,
) -> Rotor {
    let stations = (0..=40)
        .map(|i| {
            let r = hub + (radius - hub) * f64::from(i) / 40.0;
            Station {
                radius: r,
                chord: chord(r),
                twist: twist(r),
                section: 0,
            }
        })
        .collect();
    Rotor::new(blades, hub, radius, stations, vec![section]).expect("a rotor")
}

/// A model propeller of 254 mm with a constant pitch of 150 mm.
pub fn plain() -> Rotor {
    let section = estimate::estimate(&Outline::naca4(0.04, 0.4, 0.12), 6.0).expect("data");
    rotor(
        2,
        0.02,
        0.127,
        |_| 0.02,
        |r| (0.15 / (2.0 * PI * r)).atan(),
        section,
    )
}

/// Triangles as they are collected.
#[derive(Default)]
pub struct Mesh {
    pub points: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
}

impl Mesh {
    /// Closed rings of points joined one to the next, all as long.
    fn join(&mut self, rings: &[Vec<Vec3>], around: bool) {
        let first = self.points.len();
        let size = rings[0].len();
        self.points.extend(rings.iter().flatten());
        let count = if around { rings.len() } else { rings.len() - 1 };
        for i in 0..count {
            let next = (i + 1) % rings.len();
            for j in 0..size {
                let k = (j + 1) % size;
                let at = |ring: usize, point: usize| (first + ring * size + point) as u32;
                self.triangles.push([at(i, j), at(i, k), at(next, k)]);
                self.triangles.push([at(i, j), at(next, k), at(next, j)]);
            }
        }
    }

    /// A ring closed by triangles from its middle.
    fn cap(&mut self, ring: &[Vec3], turned: bool) {
        let first = self.points.len() as u32;
        let size = ring.len() as u32;
        let n = f64::from(size);
        self.points.extend(ring);
        let middle = [0, 1, 2].map(|k| ring.iter().map(|p| p[k]).sum::<f64>() / n);
        self.points.push(middle);
        for j in 0..size {
            let (a, b) = (first + j, first + (j + 1) % size);
            let (a, b) = if turned { (a, b) } else { (b, a) };
            self.triangles.push([a, b, first + size]);
        }
    }

    /// Every point moved.
    pub fn moved(mut self, by: impl Fn(Vec3) -> Vec3) -> Self {
        self.points.iter_mut().for_each(|p| *p = by(*p));
        self
    }
}

/// How a modelled propeller is made (mm).
pub struct Modelled {
    pub blades: usize,
    pub radius: f64,
    pub hub: f64,
    pub bore: f64,
    pub chord: fn(f64) -> f64,
    pub twist: fn(f64) -> f64,
    pub section: Outline,
    /// Turning toward the rising angle about +z, and pulling along +z.
    pub ahead: bool,
    pub up: bool,
}

impl Modelled {
    /// Each blade a closed body from inside the hub, the hub a tube, all
    /// about the z axis.
    pub fn mesh(&self) -> Mesh {
        let mut mesh = Mesh::default();
        let outline = self.section.points();
        let (ahead, up) = [self.ahead, self.up]
            .map(|yes| if yes { 1.0 } else { -1.0 })
            .into();
        for blade in 0..self.blades {
            let azimuth = 2.0 * PI * blade as f64 / self.blades as f64;
            let inner = 0.5 * (self.hub + self.bore);
            let rings: Vec<Vec<Vec3>> = (0..=120)
                .map(|i| {
                    let r = inner + (self.radius - inner) * f64::from(i) / 120.0;
                    let (chord, (s, c)) = ((self.chord)(r), (self.twist)(r).sin_cos());
                    outline
                        .iter()
                        .map(|p| {
                            let (x, y) = (chord * (p[0] - 0.25), chord * p[1]);
                            let angle = azimuth - ahead * (x * c + y * s) / r;
                            [r * angle.cos(), r * angle.sin(), up * (y * c - x * s)]
                        })
                        .collect()
                })
                .collect();
            mesh.join(&rings, false);
            mesh.cap(&rings[0], false);
            mesh.cap(&rings[120], true);
        }
        let circle = |r: f64, z: f64| -> Vec<Vec3> {
            (0..72)
                .map(|i| {
                    let (s, c) = (f64::from(i) * PI / 36.0).sin_cos();
                    [r * c, r * s, z]
                })
                .collect()
        };
        let high = 0.6 * self.hub;
        let tube = [
            circle(self.bore, -high),
            circle(self.hub, -high),
            circle(self.hub, high),
            circle(self.bore, high),
        ];
        mesh.join(&tube, true);
        mesh
    }
}
