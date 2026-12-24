// SPDX-License-Identifier: MIT
//! The sheet of its cone or torus each face lies on (mitcad#5949).
//!
//! A cone has two nappes, and a torus whose tube is wider than its major
//! radius crosses itself: its inner sheet lies about the axis, inside the
//! outer one. FieldCraft's [`AnalyticSurface`] is one of the two, the nappe
//! where the radius grows and the outer sheet, and a face on the other one
//! was given to it as if it lay there. Our own steps took the nearer of the
//! two already ([`crate::fieldcraft::project`], mitcad#5951), but the volume
//! mesher's sizing, refinement, smoothing and snap did not: it keeps a
//! point of the exact surface within half a triangle's size of the face's
//! triangles. On the domed head of the comparison's screw (a tube of
//! 54.87 mm round a circle of 8.25 mm) the outer sheet is 0.53 mm off the
//! head at its slot, 1.8 mm from the axis, and 1.22 mm at 4 mm, and a
//! triangle's half size is 1.25 mm: the nodes there went onto the outer
//! sheet. The snap after it could not bring them all back: nine stayed up to
//! 0.62 mm off, and the body's worst elements were those on the head.
//!
//! The other sheet can be told to FieldCraft as it is: the other nappe is
//! the same cone with its axis turned round, and a torus of the major
//! radius -R is the tube round the circle's far point in every meridian
//! plane, which is the inner sheet. Its projection, its slide along the
//! surface and its normals are then the face's own.

use fieldcraft_mesh::tet::geometry::AnalyticSurface;
use mitcad_vec3::{self as v3, Vec3};

use crate::fieldcraft::analytic;
use crate::surface::{FaceSurface, SurfaceMesh};

/// The other sheet of a cone or of a torus that crosses itself; none for
/// another surface.
fn other_sheet(surface: &FaceSurface) -> Option<FaceSurface> {
    match *surface {
        // The same apex: `origin - axis * radius / tan(half_angle)`.
        FaceSurface::Cone {
            origin,
            axis,
            radius,
            half_angle,
        } => Some(FaceSurface::Cone {
            origin,
            axis: v3::scale(axis, -1.0),
            radius: -radius,
            half_angle,
        }),
        FaceSurface::Torus {
            center,
            axis,
            major,
            minor,
        } if minor > major.abs() => Some(FaceSurface::Torus {
            center,
            axis,
            major: -major,
            minor,
        }),
        _ => None,
    }
}

/// A face with two sheets to choose from, and the farthest its triangles'
/// corners lie off each.
struct Choice {
    own: AnalyticSurface,
    other: AnalyticSurface,
    turned: FaceSurface,
    off: [f64; 2],
}

/// How far `p` lies off `surface`; infinite where it has no closest point.
fn off(surface: &AnalyticSurface, p: Vec3) -> f64 {
    surface
        .project(p)
        .map_or(f64::INFINITY, |q| v3::distance(p, q))
}

/// The faces' surfaces, each cone and torus turned to the sheet that the
/// corners of its face's triangles lie on: the one whose farthest corner is
/// nearer, its own where neither is.
pub(crate) fn of_faces(surface: &SurfaceMesh) -> Vec<FaceSurface> {
    let mut choices: Vec<Option<Choice>> = surface
        .surfaces
        .iter()
        .map(|own| {
            let turned = other_sheet(own)?;
            Some(Choice {
                own: analytic(own)?,
                other: analytic(&turned)?,
                turned,
                off: [0.0; 2],
            })
        })
        .collect();
    if choices.iter().any(Option::is_some) {
        let t = &surface.triangulation;
        for (i, &face) in t.faces.iter().enumerate() {
            let Some(Some(choice)) = choices.get_mut(face as usize) else {
                continue;
            };
            for p in t.corners(i) {
                choice.off[0] = choice.off[0].max(off(&choice.own, p));
                choice.off[1] = choice.off[1].max(off(&choice.other, p));
            }
        }
    }
    surface
        .surfaces
        .iter()
        .zip(choices)
        .map(|(own, choice)| match choice {
            Some(choice) if choice.off[1] < choice.off[0] => choice.turned,
            _ => own.clone(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::f64::consts::FRAC_PI_4;

    use super::*;
    use crate::surface::Triangulation;

    /// The screw's head: the torus's circle and tube, the axis along -Z.
    const MAJOR: f64 = 8.25;
    const MINOR: f64 = 54.873_718_663_856;
    const DOWN: Vec3 = [0.0, 0.0, -1.0];

    /// The head's height at `r` from its axis.
    fn head(r: f64) -> f64 {
        (MINOR * MINOR - (r + MAJOR) * (r + MAJOR)).sqrt()
    }

    /// A strip round the axis over an eighth of a turn, from radius and
    /// height `a` to `b`, all of face `face`.
    fn strip(t: &mut Triangulation, face: u32, a: [f64; 2], b: [f64; 2]) {
        let first = t.points.len() as u32;
        for i in 0..=4 {
            let (s, c) = (FRAC_PI_4 * f64::from(i) / 4.0).sin_cos();
            for [r, z] in [a, b] {
                t.points.push([r * c, r * s, z]);
            }
        }
        for i in 0..4 {
            let q = first + 2 * i;
            t.triangles
                .extend([[q, q + 1, q + 2], [q + 1, q + 3, q + 2]]);
            t.faces.extend([face, face]);
        }
    }

    fn torus(major: f64, minor: f64) -> FaceSurface {
        FaceSurface::Torus {
            center: [0.0; 3],
            axis: DOWN,
            major,
            minor,
        }
    }

    /// A 45° cone about -Z of `radius` at the height `z`.
    fn cone(z: f64, radius: f64) -> FaceSurface {
        FaceSurface::Cone {
            origin: [0.0, 0.0, z],
            axis: DOWN,
            radius,
            half_angle: FRAC_PI_4,
        }
    }

    /// The screw's head on its torus's inner sheet and the chamfer under it
    /// beyond its cone's apex are turned; a cone's face where the radius
    /// grows, the outer sheet of the same torus and an ordinary torus stay.
    #[test]
    fn each_face_gets_the_sheet_it_lies_on() {
        let mut t = Triangulation::default();
        strip(&mut t, 0, [1.8, head(1.8)], [6.0, head(6.0)]);
        strip(&mut t, 0, [6.0, head(6.0)], [10.0, head(10.0)]);
        // The apex at 34.25 + 7.5 = 41.75: 10 mm wide at the head's rim.
        strip(&mut t, 1, [10.0, 51.75], [7.5, 49.25]);
        strip(&mut t, 2, [7.5, 34.25], [9.5, 32.25]);
        let outer = |r: f64| (MINOR * MINOR - (r - MAJOR) * (r - MAJOR)).sqrt();
        strip(&mut t, 3, [6.0, outer(6.0)], [10.0, outer(10.0)]);
        strip(&mut t, 4, [4.0, 0.0], [5.0, 1.0]);
        let given = vec![
            torus(MAJOR, MINOR),
            cone(34.25, 7.5),
            cone(34.25, 7.5),
            torus(MAJOR, MINOR),
            torus(5.0, 1.0),
        ];
        let surface = SurfaceMesh {
            triangulation: t,
            surfaces: given.clone(),
            reference: None,
            volume: None,
        };
        let turned = of_faces(&surface);
        assert_eq!(turned[0], torus(-MAJOR, MINOR));
        assert_eq!(
            turned[1],
            FaceSurface::Cone {
                origin: [0.0, 0.0, 34.25],
                axis: [0.0, 0.0, 1.0],
                radius: -7.5,
                half_angle: FRAC_PI_4,
            }
        );
        assert_eq!(turned[2..], given[2..]);
        // Every corner on its face's sheet, by FieldCraft's own projection.
        let exact: Vec<_> = turned.iter().filter_map(analytic).collect();
        assert_eq!(exact.len(), 5);
        let t = &surface.triangulation;
        for (i, &face) in t.faces.iter().enumerate() {
            for p in t.corners(i) {
                let d = off(&exact[face as usize], p);
                assert!(d < 1e-9, "face {face}: {d}");
            }
        }
    }

    /// FieldCraft on the turned torus: a point of the head 4 mm from the
    /// axis stays where it is (the torus as given moved it 1.22 mm), its
    /// slide along the head stays on the head, and its normal is the head's
    /// (17.5° from the outer sheet's).
    #[test]
    fn fieldcraft_takes_the_inner_sheet_as_a_torus_of_a_negative_radius() {
        let given = analytic(&torus(MAJOR, MINOR)).expect("a torus");
        let turned = analytic(&torus(-MAJOR, MINOR)).expect("a torus");
        let p = [4.0, 0.0, head(4.0)];
        assert!((off(&given, p) - 1.2162).abs() < 1e-3);
        assert!(off(&turned, p) < 1e-9);

        let moved = turned.slide(p, [0.5, 0.3, 0.0]).expect("slides");
        let r = moved[0].hypot(moved[1]);
        assert!((moved[2] - head(r)).abs() < 1e-9, "{moved:?}");
        assert!((v3::distance(moved, p) - 0.6).abs() < 0.1, "{moved:?}");

        // Out of the head: from the far point of the circle.
        let out = v3::unit([4.0 + MAJOR, 0.0, p[2]]).expect("a direction");
        let normal = turned.normal_at(p).expect("a normal");
        assert!(v3::distance(normal, out) < 1e-9, "{normal:?}");
        let turn = v3::dot(given.normal_at(p).expect("a normal"), out).acos();
        assert!((turn.to_degrees() - 17.5).abs() < 0.1, "{turn}");
    }
}
