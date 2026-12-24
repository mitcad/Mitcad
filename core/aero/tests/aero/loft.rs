// SPDX-License-Identifier: MIT
//! Triangulated bodies of wings with known sections, for the tests of the
//! reading here and of the study in `core/model`.

use mitcad_aero::reader::Solid;
use mitcad_airfoil::Outline;
use mitcad_vec3::Vec3;

/// A section of a body: the leading edge (mm; x aft, y right, z up), chord,
/// twist (degrees), and the share of the chord it runs from and to.
#[derive(Clone, Copy)]
pub struct Rib {
    pub leading: Vec3,
    pub chord: f64,
    pub twist: f64,
    pub from: f64,
    pub to: f64,
}

pub fn rib(leading: Vec3, chord: f64, twist: f64) -> Rib {
    Rib {
        leading,
        chord,
        twist,
        from: 0.0,
        to: 1.0,
    }
}

/// The outline of `section` between two places along the chord.
fn part(section: &Outline, from: f64, to: f64) -> Vec<[f64; 2]> {
    if from == 0.0 && to == 1.0 {
        let mut points = section.points();
        points.pop();
        return points;
    }
    let points = section.points();
    let front = points.len() / 2;
    let side = |list: &[[f64; 2]], x: f64| {
        let i = list
            .windows(2)
            .position(|w| (w[0][0] - x) * (w[1][0] - x) <= 0.0)
            .expect("a place on the section");
        let (a, b) = (list[i], list[i + 1]);
        a[1] + (x - a[0]) / (b[0] - a[0]) * (b[1] - a[1])
    };
    let places: Vec<f64> = (0..=24)
        .map(|i| from + (to - from) * f64::from(i) / 24.0)
        .map(|x: f64| x.clamp(1e-5, 1.0 - 1e-5))
        .collect();
    let above = places
        .iter()
        .rev()
        .map(|&x| [x, side(&points[..=front], x)]);
    let below = places.iter().map(|&x| [x, side(&points[front..], x)]);
    above.chain(below).collect()
}

/// A body lofted straight through ribs, its ends flat. `lean` turns each
/// section across the span by the dihedral, `upright` stands it up as a
/// fin.
pub fn loft(section: &Outline, ribs: &[Rib], lean: f64, upright: bool) -> Solid {
    let mut points: Vec<Vec3> = Vec::new();
    let count = part(section, ribs[0].from, ribs[0].to).len() as u32;
    for r in ribs {
        let (sin, cos) = r.twist.to_radians().sin_cos();
        for [x, y] in part(section, r.from, r.to) {
            let along = r.chord * (x * cos + y * sin);
            let across = r.chord * (y * cos - x * sin);
            let [lx, ly, lz] = r.leading;
            points.push(if upright {
                [lx + along, ly - across, lz]
            } else {
                [
                    lx + along,
                    ly - across * lean.sin(),
                    lz + across * lean.cos(),
                ]
            });
        }
    }
    let mut triangles = Vec::new();
    for k in 0..ribs.len() as u32 - 1 {
        for i in 0..count {
            let j = (i + 1) % count;
            let (a, b) = (k * count + i, k * count + j);
            let (c, d) = (a + count, b + count);
            triangles.extend([[a, b, d], [a, d, c]]);
        }
    }
    let last = (ribs.len() as u32 - 1) * count;
    for i in 1..count - 1 {
        triangles.push([0, i + 1, i]);
        triangles.push([last, last + i, last + i + 1]);
    }
    Solid { points, triangles }
}

/// The body's mirror image over y = 0.
pub fn mirrored(solid: &Solid) -> Solid {
    Solid {
        points: solid.points.iter().map(|p| [p[0], -p[1], p[2]]).collect(),
        triangles: solid.triangles.iter().map(|t| [t[0], t[2], t[1]]).collect(),
    }
}
