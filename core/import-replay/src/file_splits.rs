// SPDX-License-Identifier: MIT
//! The file's splits and slivers in the final body comparison (mitcad#4832).
//!
//! A body stored in the file can keep faces that the replay need not make:
//! a face split along a line on one surface (a rounding of the file's that
//! reaches a few micrometres farther and cuts a narrow plane in two, a
//! circle the sketch drew as arcs with a gap of a tenth of a micrometre),
//! and slivers narrower than the import's geometric tolerance (a rounding
//! ending on an edge a few micrometres long). The replay's body then has
//! fewer faces, the volumes and surfaces agree within the tolerance. The
//! final comparison counts how many of the file's faces are such
//! ([`BodyReport::file_split_faces`](crate::report::BodyReport)), and a
//! replayed body with at least the file's faces less those, and at most the
//! file's, has the file's faces.
//!
//! Only reads the shapes.

use mitcad_model::Kernel;
use mitcad_model::datum::{SurfaceGeometry, Vec3};
use mitcad_model::kernel::FaceInfo;

use crate::geom;

/// Bodies of more faces than this are not looked at for the file's splits:
/// each face's area and box are measured.
pub(crate) const SPLIT_FACES: usize = 1000;

/// A face as the count looks at it: its surface, area (mm²) and a box that
/// holds it (None where none is known).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SplitFace {
    pub surface: SurfaceGeometry,
    pub area: f64,
    pub bounds: Option<[Vec3; 2]>,
}

/// What [`file_splits`] found: the file's faces narrower than the tolerance,
/// and its faces in pieces, each with the area of the replay's face and the
/// areas of the file's pieces of it.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct FileSplits {
    pub slivers: Vec<f64>,
    pub pieces: Vec<(f64, Vec<f64>)>,
}

impl FileSplits {
    /// How many of the file's faces the replay need not have: every sliver
    /// and every piece but one of each face in pieces.
    pub fn count(&self) -> usize {
        self.slivers.len()
            + self
                .pieces
                .iter()
                .map(|(_, p)| p.len().saturating_sub(1))
                .sum::<usize>()
    }

    /// For the trace: the slivers' areas, and each face in pieces as the
    /// replay's area against the pieces' (`2.1571 = 1.8374 + 0.3196`).
    pub fn areas(&self) -> (String, String) {
        let pieces: Vec<String> = self
            .pieces
            .iter()
            .map(|(whole, p)| {
                let p: Vec<String> = p.iter().map(|a| format!("{a:.4}")).collect();
                format!("{whole:.4} = {}", p.join(" + "))
            })
            .collect();
        let slivers: Vec<String> = self.slivers.iter().map(|a| format!("{a:.2e}")).collect();
        (slivers.join(", "), pieces.join("; "))
    }
}

/// The file's splits and slivers in its stored body `file` against the
/// replay's body `replay`, within `tolerance` (mm, the import's geometric
/// tolerance). None where a body has more than [`SPLIT_FACES`] faces or the
/// kernel cannot measure them.
pub(crate) fn measure<K: Kernel>(
    kernel: &K,
    file: &K::Shape,
    replay: &K::Shape,
    tolerance: f64,
) -> Option<FileSplits> {
    let faces = |shape: &K::Shape| -> Option<Vec<SplitFace>> {
        let info: Vec<FaceInfo> = kernel.faces(shape).ok()?;
        if info.len() > SPLIT_FACES {
            return None;
        }
        let geometries = kernel.face_geometries(shape).ok()?;
        let boxes = kernel.face_boxes(shape).ok()?;
        if geometries.len() != info.len() || boxes.len() != info.len() {
            return None;
        }
        Some(
            info.into_iter()
                .zip(geometries)
                .zip(boxes)
                .map(|((face, (_, surface)), bounds)| SplitFace {
                    surface,
                    area: face.area,
                    bounds: bounded(bounds),
                })
                .collect(),
        )
    };
    Some(file_splits(&faces(file)?, &faces(replay)?, tolerance))
}

/// A box as [`Kernel::face_boxes`] gives it, None for an unbounded one.
fn bounded(bounds: [Vec3; 2]) -> Option<[Vec3; 2]> {
    let finite = bounds
        .iter()
        .flatten()
        .all(|v| v.is_finite() && v.abs() < 1e99);
    finite.then_some(bounds)
}

/// The length of a box's diagonal.
fn diagonal(bounds: &[Vec3; 2]) -> f64 {
    geom::distance(bounds[0], bounds[1])
}

/// The middle of a box.
fn middle(bounds: &[Vec3; 2]) -> Vec3 {
    geom::scale(geom::add(bounds[0], bounds[1]), 0.5)
}

/// Whether the point lies in the box widened by `slack` on every side.
fn inside(point: Vec3, bounds: &[Vec3; 2], slack: f64) -> bool {
    (0..3).all(|i| point[i] >= bounds[0][i] - slack && point[i] <= bounds[1][i] + slack)
}

/// Whether a face is narrower than `tolerance`: its area over the diagonal
/// of a box that holds it (no more than its mean width for a strip, about
/// its size for a compact face) within it.
fn sliver(face: &SplitFace, tolerance: f64) -> bool {
    face.bounds
        .as_ref()
        .is_some_and(|b| face.area <= tolerance * diagonal(b))
}

/// Whether two faces are the same face by surface kind and area (as the
/// trace of the final comparison pairs them).
fn same_face(a: &SplitFace, b: &SplitFace) -> bool {
    a.surface.kind() == b.surface.kind() && (a.area - b.area).abs() <= 1e-6 * a.area.max(1.0)
}

/// Whether the axes (unit vectors, either way) are parallel within `angle`
/// (radians, its sine).
fn parallel(a: Vec3, b: Vec3, angle: f64) -> bool {
    geom::norm(geom::cross(a, b)) <= angle
}

/// How far the point lies from the line through `origin` along the unit
/// `axis`.
fn off_line(point: Vec3, origin: Vec3, axis: Vec3) -> f64 {
    geom::norm(geom::cross(geom::sub(point, origin), axis))
}

/// Whether the piece's surface is the whole face's within `tolerance` over
/// a face of size `size` (mm): of one kind, and for planes, cylinders,
/// cones, spheres and tori the same surface (an angle off by at most
/// `tolerance / size`, lengths by at most `tolerance`). Other surfaces (a
/// spline) by their kind only: where they lie the pieces' places and areas
/// tell.
fn one_surface(
    piece: &SurfaceGeometry,
    whole: &SurfaceGeometry,
    tolerance: f64,
    size: f64,
) -> bool {
    let angle = tolerance / size.max(tolerance);
    match (piece, whole) {
        (
            SurfaceGeometry::Plane {
                origin: o1,
                normal: n1,
            },
            SurfaceGeometry::Plane {
                origin: o2,
                normal: n2,
            },
        ) => {
            // (The origin is the plane's point nearest the model origin.)
            let same_way = geom::dot(*n1, *n2) >= 0.0;
            let d1 = geom::dot(*o1, *n1);
            let d2 = geom::dot(*o2, *n2);
            parallel(*n1, *n2, angle)
                && (if same_way { d1 - d2 } else { d1 + d2 }).abs() <= tolerance
        }
        (
            SurfaceGeometry::Cylinder {
                origin: o1,
                axis: a1,
                radius: r1,
            },
            SurfaceGeometry::Cylinder {
                origin: o2,
                axis: a2,
                radius: r2,
            },
        ) => {
            parallel(*a1, *a2, angle)
                && off_line(*o1, *o2, *a2) <= tolerance
                && (r1 - r2).abs() <= tolerance
        }
        (
            SurfaceGeometry::Cone {
                origin: o1,
                axis: a1,
                radius: r1,
                half_angle: h1,
            },
            SurfaceGeometry::Cone {
                origin: o2,
                axis: a2,
                radius: r2,
                half_angle: h2,
            },
        ) => {
            // The piece's half-angle along the whole's axis, and the
            // whole's radius where the piece's origin stands.
            let h1 = if geom::dot(*a1, *a2) >= 0.0 {
                *h1
            } else {
                -*h1
            };
            let along = geom::dot(geom::sub(*o1, *o2), *a2);
            parallel(*a1, *a2, angle)
                && off_line(*o1, *o2, *a2) <= tolerance
                && (h1 - h2).abs() <= angle
                && (r1 - (r2 + along * h2.tan())).abs() <= tolerance
        }
        (
            SurfaceGeometry::Sphere {
                center: c1,
                radius: r1,
            },
            SurfaceGeometry::Sphere {
                center: c2,
                radius: r2,
            },
        ) => geom::distance(*c1, *c2) <= tolerance && (r1 - r2).abs() <= tolerance,
        (
            SurfaceGeometry::Torus {
                center: c1,
                axis: a1,
                major_radius: m1,
                minor_radius: n1,
            },
            SurfaceGeometry::Torus {
                center: c2,
                axis: a2,
                major_radius: m2,
                minor_radius: n2,
            },
        ) => {
            geom::distance(*c1, *c2) <= tolerance
                && parallel(*a1, *a2, angle)
                && (m1 - m2).abs() <= tolerance
                && (n1 - n2).abs() <= tolerance
        }
        (SurfaceGeometry::Other { kind: k1 }, SurfaceGeometry::Other { kind: k2 }) => k1 == k2,
        _ => false,
    }
}

/// How far (relative) the areas of a face of the file's and one of the
/// replay's on one surface and place may differ for them to be one face
/// that the two build a little apart: the file's roundings a few
/// micrometres wider than the replay's differ by about 1e-3 at most in the
/// designs looked at.
const NEAR_AREA: f64 = 1e-3;

/// Whether a face of the file's (`piece`) lies on a face of the replay's
/// (`whole`): its box's middle within the whole's box, widened by
/// `tolerance`, and on its surface ([`one_surface`]).
fn on(piece: &SplitFace, whole: &SplitFace, tolerance: f64) -> bool {
    let (Some(at), Some(bounds)) = (piece.bounds.as_ref(), whole.bounds.as_ref()) else {
        return false;
    };
    inside(middle(at), bounds, tolerance)
        && one_surface(&piece.surface, &whole.surface, tolerance, diagonal(bounds))
}

/// Of the file's faces on a face of the replay's (`candidates`, indices
/// into `file`), the two or more whose areas add up closest to its area
/// (`whole`): another face of the file's on the same kind of spline in the
/// same box does not spoil the pieces. Of more than [`CANDIDATES`] faces,
/// all of them. None for fewer than two.
fn closest_pieces(candidates: &[usize], file: &[SplitFace], whole: f64) -> Option<Vec<usize>> {
    if candidates.len() < 2 {
        return None;
    }
    if candidates.len() > CANDIDATES {
        return Some(candidates.to_vec());
    }
    let mut best: Option<(f64, u32)> = None;
    for mask in 1u32..(1 << candidates.len()) {
        if mask.count_ones() < 2 {
            continue;
        }
        let sum: f64 = candidates
            .iter()
            .enumerate()
            .filter(|(k, _)| mask & (1 << k) != 0)
            .map(|(_, &i)| file[i].area)
            .sum();
        let off = (sum - whole).abs();
        if best.is_none_or(|(b, _)| off < b) {
            best = Some((off, mask));
        }
    }
    let (_, mask) = best?;
    Some(
        candidates
            .iter()
            .enumerate()
            .filter(|(k, _)| mask & (1 << k) != 0)
            .map(|(_, &i)| i)
            .collect(),
    )
}

/// The most faces of the file's on one face of the replay's whose subsets
/// [`closest_pieces`] tries.
const CANDIDATES: usize = 12;

/// The file's faces (`file`) that the replay's (`replay`) need not have,
/// within `tolerance` (mm):
///
/// - slivers: faces narrower than the tolerance ([`sliver`]);
/// - pieces: two or more of the file's faces, none a sliver, on the surface
///   of one face of the replay's, each in the middle within a box that holds
///   it (widened by the tolerance), whose areas add up to its area within
///   the tolerance times the box's diagonal (the strip of a few micrometres
///   that joins them in the replay, or the file's sliver between them).
///
/// Faces the two bodies have as they are ([`same_face`]) are paired first,
/// one with one, each of the file's with the nearest of the replay's (a
/// body holds a patterned face more than once, the file one of them whole
/// and another in pieces), then those on one surface and place whose areas
/// differ by at most [`NEAR_AREA`]; paired faces are neither slivers nor
/// pieces, nor the faces in pieces.
pub(crate) fn file_splits(file: &[SplitFace], replay: &[SplitFace], tolerance: f64) -> FileSplits {
    let mut found = FileSplits::default();
    let apart = |a: &SplitFace, b: &SplitFace| match (&a.bounds, &b.bounds) {
        (Some(x), Some(y)) => geom::distance(middle(x), middle(y)),
        _ => f64::INFINITY,
    };
    let mut as_it_is = vec![false; file.len()];
    let mut paired = vec![false; replay.len()];
    for (i, face) in file.iter().enumerate() {
        let nearest = (0..replay.len())
            .filter(|&j| !paired[j] && same_face(face, &replay[j]))
            .min_by(|&a, &b| apart(face, &replay[a]).total_cmp(&apart(face, &replay[b])));
        if let Some(j) = nearest {
            paired[j] = true;
            as_it_is[i] = true;
        }
    }
    // (The larger faces of the replay's first: a small one's box does not
    // take the pieces of a larger one around it.)
    let mut order: Vec<usize> = (0..replay.len()).filter(|&j| !paired[j]).collect();
    order.sort_by(|&a, &b| replay[b].area.total_cmp(&replay[a].area));
    // Then the faces of one surface and place whose areas differ a little
    // (a rounding a few micrometres wider): one face, not pieces of it, so
    // that a small face of the file's beside it is not taken for a piece.
    for &j in &order {
        let nearest = (0..file.len())
            .filter(|&i| !as_it_is[i] && on(&file[i], &replay[j], tolerance))
            .map(|i| (i, (file[i].area - replay[j].area).abs()))
            .filter(|(_, d)| *d <= NEAR_AREA * replay[j].area)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((i, _)) = nearest {
            as_it_is[i] = true;
            paired[j] = true;
        }
    }
    let slivers: Vec<bool> = file
        .iter()
        .zip(&as_it_is)
        .map(|(f, paired)| !paired && sliver(f, tolerance))
        .collect();
    let mut used = vec![false; file.len()];
    for (i, face) in file.iter().enumerate() {
        if slivers[i] {
            found.slivers.push(face.area);
        }
    }
    for j in order.into_iter().filter(|&j| !paired[j]) {
        let whole = &replay[j];
        let Some(bounds) = whole.bounds.as_ref() else {
            continue;
        };
        let size = diagonal(bounds);
        let candidates: Vec<usize> = (0..file.len())
            .filter(|&i| !slivers[i] && !as_it_is[i] && !used[i])
            .filter(|&i| on(&file[i], whole, tolerance))
            .collect();
        let Some(pieces) = closest_pieces(&candidates, file, whole.area) else {
            continue;
        };
        let sum: f64 = pieces.iter().map(|&i| file[i].area).sum();
        if (sum - whole.area).abs() > tolerance * size {
            continue;
        }
        for &i in &pieces {
            used[i] = true;
        }
        found
            .pieces
            .push((whole.area, pieces.iter().map(|&i| file[i].area).collect()));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOLERANCE: f64 = 0.01;

    fn plane(z: f64, area: f64, bounds: [Vec3; 2]) -> SplitFace {
        SplitFace {
            surface: SurfaceGeometry::Plane {
                origin: [0.0, 0.0, z],
                normal: [0.0, 0.0, 1.0],
            },
            area,
            bounds: Some(bounds),
        }
    }

    fn cylinder(radius: f64, area: f64, bounds: [Vec3; 2]) -> SplitFace {
        SplitFace {
            surface: SurfaceGeometry::Cylinder {
                origin: [-15.09, 0.9, 1000.0],
                axis: [0.0, 0.0, 1.0],
                radius,
            },
            area,
            bounds: Some(bounds),
        }
    }

    fn spline(area: f64, bounds: [Vec3; 2]) -> SplitFace {
        SplitFace {
            surface: SurfaceGeometry::Other {
                kind: "bspline".to_owned(),
            },
            area,
            bounds: Some(bounds),
        }
    }

    /// Faces both bodies have as they are.
    fn shared() -> Vec<SplitFace> {
        vec![
            plane(0.0, 400.0, [[0.0, 0.0, 0.0], [20.0, 20.0, 0.0]]),
            plane(10.0, 400.0, [[0.0, 0.0, 10.0], [20.0, 20.0, 10.0]]),
        ]
    }

    /// A narrow plane between two roundings that the file's roundings,
    /// reaching 2.7 µm farther, cut in two: the replay keeps it whole, its
    /// two ends joined by a strip of 0.01 mm² (a corpus design's rounding
    /// beside a pocket). The file's two pieces are its faces in pieces.
    #[test]
    fn a_plane_the_file_cuts_in_two_is_one_face_in_pieces() {
        let mut replay = shared();
        replay.push(plane(
            2.5,
            0.1079,
            [[18.6, 9.864, 2.5], [23.4, 10.135, 2.5]],
        ));
        let mut file = shared();
        file.push(plane(
            2.5,
            0.0491,
            [[22.8438, 9.8652, 2.5], [23.4, 10.1348, 2.5]],
        ));
        file.push(plane(
            2.5,
            0.0491,
            [[18.6, 9.8652, 2.5], [19.1562, 10.1348, 2.5]],
        ));
        let found = file_splits(&file, &replay, TOLERANCE);
        assert!(found.slivers.is_empty(), "{found:?}");
        assert_eq!(found.pieces, vec![(0.1079, vec![0.0491, 0.0491])]);
        assert_eq!(found.count(), 1);
        // (Pieces on another plane, 0.05 mm below, are not its.)
        let mut lower = file.clone();
        for face in &mut lower[2..] {
            face.surface = SurfaceGeometry::Plane {
                origin: [0.0, 0.0, 2.45],
                normal: [0.0, 0.0, 1.0],
            };
        }
        assert_eq!(file_splits(&lower, &replay, TOLERANCE).count(), 0);
    }

    /// A circle the file's sketch drew as two arcs with a gap of 0.1 µm,
    /// extruded 2000 mm: the file's cylinder in two pieces with a plane of
    /// 0.2 mm² between them, where the replay has one cylinder (a corpus
    /// design's first body). The plane is a sliver, the two pieces one
    /// face of the replay's. Its patterned copy, whole in both bodies, is
    /// paired with the replay's copy, not with the face in pieces.
    #[test]
    fn a_cylinder_in_two_with_a_sliver_between() {
        let copy = || {
            let mut face = cylinder(
                0.4,
                2425.704,
                [[-15.4919, -1.3001, 0.0], [-14.6919, -0.4999, 2000.0]],
            );
            face.surface = SurfaceGeometry::Cylinder {
                origin: [-15.09, -0.9, 1000.0],
                axis: [0.0, 0.0, 1.0],
                radius: 0.4,
            };
            face
        };
        let mut replay = shared();
        replay.push(cylinder(
            0.4,
            2425.704,
            [[-15.4919, 0.4999, 0.0], [-14.6919, 1.3001, 2000.0]],
        ));
        replay.push(copy());
        let mut file = shared();
        file.push(copy());
        file.push(cylinder(
            0.4,
            1256.539,
            [[-15.092, 0.4999, 0.0], [-14.6918, 0.9001, 2000.0]],
        ));
        file.push(plane(
            0.0,
            0.2,
            [[-14.6920, 0.8999, 0.0], [-14.6918, 0.9001, 2000.0]],
        ));
        file.push(cylinder(
            0.4,
            1168.968,
            [[-15.0483, 0.8999, 0.0], [-14.6918, 1.2977, 2000.0]],
        ));
        // (The sliver stands vertical: its plane is not the shared ones'.)
        file[4].surface = SurfaceGeometry::Plane {
            origin: [-14.6919, 0.0, 0.0],
            normal: [1.0, 0.0, 0.0],
        };
        let found = file_splits(&file, &replay, TOLERANCE);
        assert_eq!(found.slivers, vec![0.2]);
        assert_eq!(found.pieces, vec![(2425.704, vec![1256.539, 1168.968])]);
        assert_eq!(found.count(), 2);
        // (A cylinder of another radius is not one surface with it.)
        let mut other = file.clone();
        other[3].surface = SurfaceGeometry::Cylinder {
            origin: [-15.09, 0.9, 1000.0],
            axis: [0.0, 0.0, 1.0],
            radius: 0.5,
        };
        assert_eq!(file_splits(&other, &replay, TOLERANCE).count(), 1);
    }

    /// Planes of a rounding's end narrower than a micrometre (a corpus
    /// design's teeth: 0.0012 mm² over 2.5 mm and less) are slivers; a
    /// small face of 0.2 by 0.25 mm is not.
    #[test]
    fn faces_narrower_than_the_tolerance_are_slivers() {
        let replay = shared();
        let mut file = shared();
        file.push(plane(
            0.0,
            0.0012,
            [[-4.0001, -8.4836, 0.4999], [-3.9994, -8.4826, 3.0001]],
        ));
        file.push(plane(
            0.0,
            9.8e-8,
            [[-4.0001, -8.4836, 2.9998], [-3.9994, -8.4826, 3.0001]],
        ));
        file.push(plane(0.0, 0.05, [[1.0, 1.0, 0.0], [1.2, 1.25, 0.0]]));
        let found = file_splits(&file, &replay, TOLERANCE);
        assert_eq!(found.slivers, vec![0.0012, 9.8e-8]);
        assert_eq!(found.count(), 2);
    }

    /// A rounding face the file keeps in two spline pieces, where the
    /// replay has one (a later rounding's split in a corpus design): the
    /// pieces' areas add up to the replay's face, their middles in its
    /// box. Faces both have as they are, and pieces whose areas do not add
    /// up, are not counted.
    #[test]
    fn spline_pieces_whose_areas_add_up() {
        let mut replay = shared();
        replay.push(spline(
            2.1571,
            [[0.99999, -4.0311, -0.2929], [1.6095, -2.4294, 1.8284]],
        ));
        let mut file = shared();
        file.push(spline(
            1.8374,
            [[0.9999, -4.0312, -0.2930], [1.6096, -2.4294, 1.8285]],
        ));
        file.push(spline(
            0.3196,
            [[0.9999, -3.3231, -0.5680], [1.6332, -2.1739, 0.6096]],
        ));
        let found = file_splits(&file, &replay, TOLERANCE);
        assert_eq!(found.pieces, vec![(2.1571, vec![1.8374, 0.3196])]);
        // (Another spline face of the file's in the same box is not one of
        // the pieces: the two whose areas add up are.)
        let mut beside = file.clone();
        beside.push(spline(0.3605, [[1.0, -3.0, 0.0], [1.4, -2.5, 0.5]]));
        let found = file_splits(&beside, &replay, TOLERANCE);
        assert_eq!(found.pieces, vec![(2.1571, vec![1.8374, 0.3196])]);
        // (A piece too large: the areas do not add up.)
        let mut larger = file.clone();
        larger[3].area = 0.5;
        assert_eq!(file_splits(&larger, &replay, TOLERANCE).count(), 0);
        // (A face of the file's on the plane of one the replay has as it
        // is, in its box, is no piece of it: that face has no pieces.)
        let mut split = shared();
        split.push(plane(0.0, 200.0, [[0.0, 0.0, 0.0], [10.0, 20.0, 0.0]]));
        assert_eq!(file_splits(&split, &shared(), TOLERANCE).count(), 0);
    }

    /// A large face of the replay's whose area differs from the file's a
    /// little (2e-4: a rounding beside it a few micrometres wider) is that
    /// face, and a small face of the file's on its plane, whose area the
    /// slack of the large face's size would hold, is no piece of it.
    #[test]
    fn a_face_a_little_apart_takes_no_pieces() {
        let mut replay = shared();
        replay.push(plane(5.0, 100.02, [[0.0, 0.0, 5.0], [10.0, 10.0, 5.0]]));
        let mut file = shared();
        file.push(plane(5.0, 100.0, [[0.0, 0.0, 5.0], [10.0, 10.0, 5.0]]));
        file.push(plane(5.0, 0.04, [[4.9, 4.9, 5.0], [5.1, 5.1, 5.0]]));
        assert_eq!(file_splits(&file, &replay, TOLERANCE).count(), 0);
    }

    /// The replay's face the file has as it is takes no pieces, and a body
    /// whose faces are the file's has none of its splits.
    #[test]
    fn the_same_faces_have_no_splits() {
        let mut replay = shared();
        replay.push(plane(
            2.5,
            0.1079,
            [[18.6, 9.864, 2.5], [23.4, 10.135, 2.5]],
        ));
        assert_eq!(
            file_splits(&replay, &replay, TOLERANCE),
            FileSplits::default()
        );
    }
}
