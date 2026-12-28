// SPDX-License-Identifier: MIT
//! The mesh under the heads of a study's bolt connectors (mitcad#6634): a
//! head presses a ring round its hole that is a fifth of the bolt's diameter
//! wide, less than an element of the default size. Two elements lie across
//! it, at both ends of a hole's wall (the pressure under the head leaves
//! through the joint round the same hole), or on the faces picked instead of
//! the wall. The end where a hole stops inside the part, a blind or tapped
//! one's floor, stays as it is: no head presses there.

use std::collections::BTreeSet;

use mitcad_tetmesh::{FaceSurface, LocalRegion, LocalSize};
use mitcad_vec3::{self as v3, Vec3};

use super::SimulationStudy;
use super::bolts::{BoltSpec, wider_than_a_head};
use super::mesher::{AnalysisBody, face_indices};
use crate::topo::FaceName;

/// How many elements lie across the ring a head presses.
const ACROSS_RING: f64 = 2.0;

/// The middle of that ring from the bolt's axis, in bolt diameters: a head
/// 1.5 across over a hole of 1.1.
const RING_MIDDLE: f64 = 0.65;

/// The least cosine between the axis and the normal of a face that closes a
/// hole: a flat floor's is 1, a drill's cone's of 118 degrees 0.86, a wall's 0.
const ACROSS_AXIS: f64 = 0.1;

/// The faces at both ends of the study's connectors that are solved, and
/// their bolts' diameters.
fn connectors(study: &SimulationStudy) -> impl Iterator<Item = (&[Vec<FaceName>; 2], f64)> {
    let solved = study.bolts.iter().filter(|bolt| !bolt.suppressed);
    solved.filter_map(|bolt| match &bolt.kind {
        BoltSpec::Connector { ends, diameter, .. } => Some((ends, *diameter)),
        BoltSpec::Body { .. } => None,
    })
}

/// Whether the mesh is made finer under a head.
pub fn has_heads(study: &SimulationStudy) -> bool {
    connectors(study).next().is_some()
}

/// What the mesh under the heads depends on, for its key.
pub fn heads_text(study: &SimulationStudy) -> String {
    connectors(study)
        .map(|(ends, diameter)| format!("{ends:?} {diameter};"))
        .collect()
}

/// Makes a body's mesh finer where the heads and the nuts of the study's
/// connectors press on it, unless the study gives those faces a size of
/// their own.
pub fn finer_under_heads(study: &SimulationStudy, body: &mut AnalysisBody) {
    let mut done: BTreeSet<Vec<u32>> = BTreeSet::new();
    for (ends, diameter) in connectors(study) {
        for names in ends {
            let sized = study
                .mesh
                .local
                .iter()
                .any(|local| local.at.faces.iter().any(|face| names.contains(face)));
            let mut picked: Vec<u32> = names
                .iter()
                .flat_map(|name| face_indices(&body.faces, name))
                .collect();
            picked.sort_unstable();
            picked.dedup();
            // One hole through every part is given at both ends.
            if sized || picked.is_empty() || !done.insert(picked.clone()) {
                continue;
            }
            let least = body.sizes.min_size.unwrap_or(0.0);
            let found = under_head(body, &picked, diameter);
            body.sizes
                .local
                .extend(found.into_iter().map(|local| LocalSize {
                    size: local.size.max(least),
                    ..local
                }));
        }
    }
}

/// The sizes at one end of a connector on the faces `picked`.
fn under_head(body: &AnalysisBody, picked: &[u32], diameter: f64) -> Vec<LocalSize> {
    let surface = &body.surface.triangulation;
    let triangles: Vec<[Vec3; 3]> = (0..surface.triangles.len())
        .filter(|&t| picked.contains(&surface.faces[t]))
        .map(|t| surface.corners(t))
        .collect();
    let wall = picked
        .iter()
        .find_map(|&face| match body.surface.surfaces.get(face as usize) {
            Some(FaceSurface::Cylinder {
                origin,
                axis,
                radius,
            }) => v3::unit(*axis).map(|axis| (*origin, axis, *radius)),
            _ => None,
        });
    let Some((origin, axis, radius)) = wall else {
        let area: f64 = triangles
            .iter()
            .map(|[a, b, c]| 0.5 * v3::norm(v3::cross(v3::sub(*b, *a), v3::sub(*c, *a))))
            .sum();
        // A plate's whole side is no head's.
        if area <= 0.0 || wider_than_a_head(area, diameter) {
            return Vec::new();
        }
        let width = area / (std::f64::consts::TAU * RING_MIDDLE * diameter);
        return vec![LocalSize {
            region: LocalRegion::Faces(picked.to_vec()),
            size: width / ACROSS_RING,
        }];
    };
    let head = mitcad_fea::bolts::head_radius(diameter, radius);
    let size = (head - radius) / ACROSS_RING;
    let levels = triangles
        .iter()
        .flatten()
        .map(|point| v3::dot(v3::sub(*point, origin), axis));
    let (low, high) = levels.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), level| {
        (low.min(level), high.max(level))
    });
    if low > high {
        return Vec::new();
    }
    // The box round the head's circle, an element deep.
    let reach = axis.map(|a| head * (1.0 - a * a).max(0.0).sqrt() + 0.5 * size * a.abs());
    [low, high]
        .into_iter()
        .filter(|level| !closed_at(body, picked, (origin, axis, radius), *level))
        .map(|level| {
            let middle = v3::add_scaled(origin, axis, level);
            LocalSize {
                region: LocalRegion::Box {
                    low: v3::sub(middle, reach),
                    high: v3::add(middle, reach),
                },
                size,
            }
        })
        .collect()
}

/// Whether the hole whose wall is `picked` (a point of its axis, the axis
/// and the radius) stops at `level` along the axis: a face that starts at
/// its rim there and leans across the axis closes it, wholly or down to a
/// narrower hole. One along the axis is more of the wall, as the other half
/// of a wall in two faces of which one is picked.
fn closed_at(
    body: &AnalysisBody,
    picked: &[u32],
    (origin, axis, radius): (Vec3, Vec3, f64),
    level: f64,
) -> bool {
    let surface = &body.surface.triangulation;
    let near = 1e-3 * radius;
    let of_wall = |t: usize| picked.contains(&surface.faces[t]);
    let from = |p: Vec3| v3::sub(p, origin);
    let rim: BTreeSet<u32> = (0..surface.triangles.len())
        .filter(|&t| of_wall(t))
        .flat_map(|t| surface.triangles[t])
        .filter(|&v| (v3::dot(from(surface.points[v as usize]), axis) - level).abs() < near)
        .collect();
    (0..surface.triangles.len())
        .filter(|&t| !of_wall(t) && surface.triangles[t].iter().any(|v| rim.contains(v)))
        .any(|t| {
            let corners = surface.corners(t);
            let [a, b, c] = corners;
            let normal = v3::unit(v3::cross(v3::sub(b, a), v3::sub(c, a)));
            normal.is_some_and(|normal| v3::dot(normal, axis).abs() > ACROSS_AXIS)
                && corners.iter().all(|corner| {
                    let out = from(*corner);
                    v3::norm(v3::add_scaled(out, axis, -v3::dot(out, axis))) < radius + near
                })
        })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use mitcad_tetmesh::{MeshSizes, SurfaceMesh, Triangulation};

    use super::*;

    /// A plate 10 mm thick with a 9 mm hole along Z at (20, 30), its wall
    /// F2:side as a square prism of points on the round, and a flat ring
    /// F1:washer of 42 mm² (two triangles of its area).
    fn plate() -> AnalysisBody {
        let mut points: Vec<Vec3> = Vec::new();
        for z in [0.0, 10.0] {
            for (x, y) in [(4.5, 0.0), (0.0, 4.5), (-4.5, 0.0), (0.0, -4.5)] {
                points.push([20.0 + x, 30.0 + y, z]);
            }
        }
        points.extend([
            [0.0, 0.0, 10.0],
            [6.0, 0.0, 10.0],
            [6.0, 7.0, 10.0],
            [0.0, 7.0, 10.0],
        ]);
        let mut triangles = Vec::new();
        for i in 0..4 {
            let j = (i + 1) % 4;
            triangles.extend([[i, i + 4, j], [j, i + 4, j + 4]]);
        }
        triangles.extend([[8, 9, 10], [8, 10, 11]]);
        AnalysisBody {
            surface: SurfaceMesh {
                triangulation: Triangulation {
                    points,
                    triangles,
                    faces: [vec![0; 8], vec![1; 2]].concat(),
                },
                surfaces: vec![
                    FaceSurface::Cylinder {
                        origin: [20.0, 30.0, 50.0],
                        axis: [0.0, 0.0, 1.0],
                        radius: 4.5,
                    },
                    FaceSurface::Plane {
                        point: [0.0, 0.0, 10.0],
                        normal: [0.0, 0.0, 1.0],
                    },
                ],
                reference: None,
                volume: None,
            },
            faces: vec![
                vec!["F2:side".parse().unwrap()],
                vec!["F1:washer".parse().unwrap()],
            ],
            edges: Vec::new(),
            sizes: MeshSizes::default(),
        }
    }

    fn sizes(change: serde_json::Value) -> Vec<LocalSize> {
        let mut study = json!({
            "name": "Plates", "bodies": [{"body": "F1.b0"}],
            "bolts": [{"name": "Bolt1", "bolt": "connector",
                       "ends": [["F2:side"], ["F2:side"]], "diameter": 8.0,
                       "preload": "force", "force": 10000.0}],
        });
        for (key, value) in change.as_object().unwrap() {
            match key.as_str() {
                "mesh" => study["mesh"] = value.clone(),
                key => study["bolts"][0][key] = value.clone(),
            }
        }
        let study: SimulationStudy = serde_json::from_value(study).unwrap();
        let mut body = plate();
        finer_under_heads(&study, &mut body);
        body.sizes.local
    }

    /// An M8's head is 12 mm across (one and a half diameters; ISO 4762's is
    /// 13 with its rounded edge): the ring over a 9 mm hole is 1.5 mm wide
    /// and takes two elements of 0.75 mm.
    #[test]
    fn two_elements_lie_across_the_ring_a_head_presses() {
        let local = sizes(json!({}));
        assert_eq!(local.len(), 2, "{local:?}");
        for (local, level) in local.iter().zip([0.0, 10.0]) {
            assert!((local.size - 0.75).abs() < 1e-12, "{local:?}");
            let LocalRegion::Box { low, high } = &local.region else {
                panic!("a box: {local:?}");
            };
            let wanted = [[14.0, 24.0, level - 0.375], [26.0, 36.0, level + 0.375]];
            assert!(v3::distance(*low, wanted[0]) < 1e-9, "{local:?}");
            assert!(v3::distance(*high, wanted[1]) < 1e-9, "{local:?}");
        }
        // A ring of 42 mm² round an M8 is 42 / (2 π 5.2) = 1.285 mm wide.
        let washer = sizes(json!({"ends": [["F1:washer"], ["F9:gone"]]}));
        let [washer] = washer.as_slice() else {
            panic!("one size: {washer:?}");
        };
        assert_eq!(washer.region, LocalRegion::Faces(vec![1]));
        assert!((washer.size - 0.6427).abs() < 1e-3, "{washer:?}");
    }

    /// A hole closed at z = 0, as a tapped one that ends in the plate: only
    /// the end it opens at gets the finer mesh.
    #[test]
    fn a_blind_holes_floor_stays() {
        let mut body = plate();
        let surface = &mut body.surface.triangulation;
        surface.triangles.extend([[0, 2, 1], [0, 3, 2]]);
        surface.faces.extend([1; 2]);
        let found = under_head(&body, &[0], 8.0);
        let [open] = found.as_slice() else {
            panic!("one size: {found:?}");
        };
        let LocalRegion::Box { low, high } = &open.region else {
            panic!("a box: {open:?}");
        };
        assert!((0.5 * (low[2] + high[2]) - 10.0).abs() < 1e-9, "{open:?}");
        // A face round the hole at that end does not close it.
        let mut body = plate();
        let surface = &mut body.surface.triangulation;
        surface.points.extend([[0.0, 0.0, 0.0], [40.0, 0.0, 0.0]]);
        surface.triangles.push([12, 3, 13]);
        surface.faces.push(1);
        assert_eq!(under_head(&body, &[0], 8.0).len(), 2);
    }

    /// A wall in two half faces of which one is picked: the other half does
    /// not close the hole, a floor under both still does.
    #[test]
    fn half_a_wall_does_not_close_the_hole() {
        let mut body = plate();
        let surface = &mut body.surface;
        surface.triangulation.faces[4..8].fill(2);
        let wall = surface.surfaces[0].clone();
        surface.surfaces.push(wall);
        assert_eq!(under_head(&body, &[0], 8.0).len(), 2);
        let surface = &mut body.surface.triangulation;
        surface.triangles.extend([[0, 2, 1], [0, 3, 2]]);
        surface.faces.extend([1; 2]);
        assert_eq!(under_head(&body, &[0], 8.0).len(), 1);
    }

    #[test]
    fn a_plates_side_and_a_size_of_the_users_stay() {
        for change in [
            // 42 mm² are more than any washer of a bolt of 2 mm.
            json!({"ends": [["F1:washer"], ["F9:gone"]], "diameter": 2.0}),
            json!({"mesh": {"local": [{"faces": ["F2:side"], "size": 2.5}]}}),
            json!({"suppressed": true}),
        ] {
            assert_eq!(sizes(change.clone()), Vec::new(), "{change}");
        }
    }
}
