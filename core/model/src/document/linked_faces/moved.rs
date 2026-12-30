// SPDX-License-Identifier: MIT
//! A round face of a linked design that moved, followed where it is
//! (mitcad#3600, GitHub #1223).
//!
//! A board with a hole, linked into an assembly and joined there by the
//! hole's rim, is widened in its own design, and the hole, dimensioned from
//! the side that moved, moves with it. The faces are followed by their
//! surfaces (`linked_faces.rs`), and a hole on another axis is on no
//! surface of the old body: the rim was gone, and the joint lost it.
//!
//! So a round face (a cylinder or a cone) that no face of its surface
//! matches is followed to the face of the new body that took its place:
//!
//! - of its size: a round face of the same kind and radius (a cone's half
//!   angle too) whose axis is parallel to its axis, wherever it is;
//! - not another face's: one that a round face of the same size of the old
//!   body is found on by its surface (a neighbouring hole that stayed)
//!   is not taken;
//! - between the same faces: every face it met in the old body that is
//!   found on its surface in the new one (the board's top and bottom)
//!   meets it in the new body too, and at least one does;
//! - the same face moved: where points inside the faces can be measured,
//!   the points of the old face moved along with its axis lie on it, and
//!   those of the new face moved back on the old one (a hole cut in two
//!   halves is followed half by half). Of several, one on which clearly
//!   more points agree than on any other.
//!
//! The face so found is the only candidate; with none (the hole was
//! deleted, or its size changed) or several (two holes of the same size
//! both moved), the face is gone as before, so a reference to it is
//! marked as broken and never jumps to a neighbouring hole. A sheet's
//! hole, whose name is only a number (`counted.rs`, mitcad#7443), is followed
//! so only where no neighbour can have taken its place.

use std::collections::{BTreeMap, BTreeSet};

use super::{Changed, Fate, Following, LinkedBody, LinkedFace, TOLERANCE};
use crate::datum::{SurfaceGeometry, Vec3};
use crate::ids::FeatureUid;
use crate::kernel::Kernel;
use crate::topo::{EdgeName, FaceName, RoleKey};
use mitcad_vec3::{add, cross, distance, norm, sub, unit};

/// How far from parallel two axes may be (the sine of the angle), and how
/// far apart two cones' half angles (radians).
const PARALLEL: f64 = 1e-6;

/// A face of the new body that may be the moved face: its number, and the
/// points that agree when the faces are moved onto each other (None when
/// none could be measured).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Candidate {
    number: u32,
    overlap: Option<usize>,
}

/// Each face's number with the numbers of the faces it meets along an
/// edge (not itself, as along a seam).
type Neighbours = BTreeMap<u32, BTreeSet<u32>>;

impl<K: Kernel> Following<'_, K> {
    /// Face `number` of the old bodies, which no face on its surface
    /// matches, followed where it moved (see the module documentation);
    /// gone when it is not round or nothing tells one face.
    pub(super) fn find_moved(
        &self,
        feature: FeatureUid,
        changed: &Changed<K::Shape>,
        number: u32,
    ) -> Fate {
        let Some((old_body, old)) = changed.old.iter().find_map(|body| {
            body.faces
                .iter()
                .find(|f| f.number == number)
                .map(|face| (body, face))
        }) else {
            return Fate::Gone;
        };
        let Some(old_axis) = axis_point(&old.surface) else {
            return Fate::Gone;
        };
        let Some(new_body) = changed.new.iter().find(|b| b.uid == old_body.uid) else {
            return Fate::Gone;
        };
        let found_at = |j: u32| match self.on_surface(feature, changed, j) {
            Fate::Same => Some(j),
            Fate::Moved(k) => Some(k),
            Fate::Gone => None,
        };
        // The faces of its size that other faces were found on (a wall named
        // by a number is told from the others below).
        let numbered = old_body.numbering.kind(old).is_some();
        let claimed: BTreeSet<u32> = old_body
            .faces
            .iter()
            .filter(|f| !numbered && f.number != number && same_size(&old.surface, &f.surface))
            .filter_map(|f| found_at(f.number))
            .collect();
        let (Some(old_next), Some(new_next)) = (
            self.neighbours(feature, &old_body.shape),
            self.neighbours(feature, &new_body.shape),
        ) else {
            return Fate::Gone;
        };
        // The faces it met, where they are now.
        let beside: BTreeSet<u32> = old_next
            .get(&number)
            .into_iter()
            .flatten()
            .filter_map(|j| found_at(*j))
            .collect();
        if beside.is_empty() {
            return Fate::Gone;
        }
        let candidates: Vec<Candidate> = new_body
            .faces
            .iter()
            .filter(|f| same_size(&old.surface, &f.surface) && !claimed.contains(&f.number))
            .filter(|f| new_next.get(&f.number).is_some_and(|n| beside.is_subset(n)))
            .filter(|f| self.number_tells(old_body, old, new_body, f))
            .map(|f| Candidate {
                number: f.number,
                overlap: axis_point(&f.surface).and_then(|to| {
                    self.moved_overlap(feature, (old_body, old), (new_body, f), sub(to, old_axis))
                }),
            })
            .collect();
        choose_moved(number, &candidates)
    }

    /// The points of the old face moved by `shift` that lie on the new
    /// face, and of the new face moved back that lie on the old one,
    /// within the tolerance; None when no distance could be measured.
    fn moved_overlap(
        &self,
        feature: FeatureUid,
        (old_body, old): (&LinkedBody<K::Shape>, &LinkedFace),
        (new_body, new): (&LinkedBody<K::Shape>, &LinkedFace),
        shift: Vec3,
    ) -> Option<usize> {
        let back = sub([0.0; 3], shift);
        let old_name = self.face_name(feature, old.number);
        let new_name = self.face_name(feature, new.number);
        let pairs = [
            (&old.points, shift, &new_body.shape, &new_name),
            (&new.points, back, &old_body.shape, &old_name),
        ];
        let mut measured = false;
        let mut on = 0;
        for (points, by, shape, face) in pairs {
            for point in points {
                let moved = add(*point, by);
                if let Ok(nearest) = self.kernel.face_point_normal(shape, face, moved) {
                    measured = true;
                    if distance(nearest.point, moved) <= TOLERANCE {
                        on += 1;
                    }
                }
            }
        }
        measured.then_some(on)
    }

    /// The faces of a linked body each face meets along an edge, by the
    /// edges' names; None when the kernel cannot list the edges.
    fn neighbours(&self, feature: FeatureUid, shape: &K::Shape) -> Option<Neighbours> {
        let mut next = Neighbours::new();
        for info in self.kernel.edges(shape).ok()? {
            let Some(edge) = info.name.and_then(|n| n.parse::<EdgeName>().ok()) else {
                continue;
            };
            let [a, b] = edge.faces();
            let (Some(a), Some(b)) = (self.number_in(a, feature), self.number_in(b, feature))
            else {
                continue;
            };
            if a != b {
                next.entry(a).or_default().insert(b);
                next.entry(b).or_default().insert(a);
            }
        }
        Some(next)
    }
}

/// The point of a round face's axis nearest to its centre; None for a
/// face that is not round.
fn axis_point(surface: &SurfaceGeometry) -> Option<Vec3> {
    match surface {
        SurfaceGeometry::Cylinder { origin, .. } | SurfaceGeometry::Cone { origin, .. } => {
            Some(*origin)
        }
        _ => None,
    }
}

fn parallel(a: Vec3, b: Vec3) -> bool {
    match (unit(a), unit(b)) {
        (Some(a), Some(b)) => norm(cross(a, b)) <= PARALLEL,
        _ => false,
    }
}

/// Two round faces of the same kind and size on parallel axes, wherever
/// the axes are.
fn same_size(a: &SurfaceGeometry, b: &SurfaceGeometry) -> bool {
    use SurfaceGeometry as S;
    match (a, b) {
        (
            S::Cylinder {
                axis: a1,
                radius: r1,
                ..
            },
            S::Cylinder {
                axis: a2,
                radius: r2,
                ..
            },
        ) => parallel(*a1, *a2) && (r1 - r2).abs() <= TOLERANCE,
        (
            S::Cone {
                axis: a1,
                radius: r1,
                half_angle: h1,
                ..
            },
            S::Cone {
                axis: a2,
                radius: r2,
                half_angle: h2,
                ..
            },
        ) => parallel(*a1, *a2) && (r1 - r2).abs() <= TOLERANCE && (h1 - h2).abs() <= PARALLEL,
        _ => false,
    }
}

/// Face `feature:import(<j>)`'s number `j`, a whole face of the feature.
pub(super) fn number_of(face: &FaceName, feature: FeatureUid) -> Option<u32> {
    match &face.key {
        Some(RoleKey::Index(j))
            if face.feature == feature
                && face.role == super::IMPORT_ROLE
                && face.split.is_empty() =>
        {
            Some(*j)
        }
        _ => None,
    }
}

/// What became of face `number` from the faces that may have taken its
/// place (see the module documentation): where points were measured on
/// every one, the one on which more than twice as many points agree as on
/// any other; where none were measured, the only one; else gone.
fn choose_moved(number: u32, candidates: &[Candidate]) -> Fate {
    let to = |k: u32| {
        if k == number {
            Fate::Same
        } else {
            Fate::Moved(k)
        }
    };
    if candidates.iter().all(|c| c.overlap.is_none()) {
        return match candidates {
            [one] => to(one.number),
            _ => Fate::Gone,
        };
    }
    // Measured on some but not all: nothing tells about the others.
    let Some(measured) = candidates
        .iter()
        .map(|c| c.overlap.map(|n| (n, c.number)))
        .collect::<Option<Vec<(usize, u32)>>>()
    else {
        return Fate::Gone;
    };
    let Some(&(best, k)) = measured.iter().max() else {
        return Fate::Gone;
    };
    let clearly = measured
        .iter()
        .filter(|(_, j)| *j != k)
        .all(|(n, _)| 2 * n < best);
    if best > 0 && clearly {
        to(k)
    } else {
        Fate::Gone
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(number: u32, overlap: Option<usize>) -> Candidate {
        Candidate { number, overlap }
    }

    fn cylinder(origin: Vec3, axis: Vec3, radius: f64) -> SurfaceGeometry {
        SurfaceGeometry::Cylinder {
            origin,
            axis,
            radius,
        }
    }

    #[test]
    fn a_hole_of_the_same_size_on_a_parallel_axis_may_be_the_moved_one() {
        let hole = cylinder([150.0, 70.0, 9.0], [0.0, 0.0, 1.0], 5.0);
        // Moved with the widened side.
        assert!(same_size(
            &hole,
            &cylinder([150.0, 110.0, 9.0], [0.0, 0.0, 1.0], 5.0)
        ));
        // The axis the other way round is the same axis.
        assert!(same_size(
            &hole,
            &cylinder([150.0, 110.0, 9.0], [0.0, 0.0, -1.0], 5.0)
        ));
        // Another size, another direction, or not round: not it.
        assert!(!same_size(
            &hole,
            &cylinder([150.0, 110.0, 9.0], [0.0, 0.0, 1.0], 4.0)
        ));
        assert!(!same_size(
            &hole,
            &cylinder([150.0, 110.0, 9.0], [1.0, 0.0, 0.0], 5.0)
        ));
        let plane = SurfaceGeometry::Plane {
            origin: [0.0, 0.0, 18.0],
            normal: [0.0, 0.0, 1.0],
        };
        assert!(!same_size(&hole, &plane));
        assert_eq!(axis_point(&plane), None);
        assert_eq!(axis_point(&hole), Some([150.0, 70.0, 9.0]));
    }

    #[test]
    fn the_one_face_that_took_its_place_is_followed() {
        // Nothing measured: the only one, under its own number or another.
        assert_eq!(choose_moved(7, &[candidate(7, None)]), Fate::Same);
        assert_eq!(choose_moved(7, &[candidate(9, None)]), Fate::Moved(9));
        // Measured: the one its moved points lie on.
        assert_eq!(choose_moved(7, &[candidate(9, Some(24))]), Fate::Moved(9));
        // A hole in two halves: the half its points lie on, not the other.
        assert_eq!(
            choose_moved(7, &[candidate(7, Some(1)), candidate(8, Some(24))]),
            Fate::Moved(8)
        );
    }

    #[test]
    fn none_or_several_leave_the_face_gone() {
        // Deleted, or another size: nothing took its place.
        assert_eq!(choose_moved(7, &[]), Fate::Gone);
        // Two holes of its size both moved: nothing tells which one.
        assert_eq!(
            choose_moved(7, &[candidate(7, None), candidate(9, None)]),
            Fate::Gone
        );
        assert_eq!(
            choose_moved(7, &[candidate(7, Some(24)), candidate(9, Some(24))]),
            Fate::Gone
        );
        assert_eq!(
            choose_moved(7, &[candidate(7, Some(24)), candidate(9, Some(13))]),
            Fate::Gone
        );
        // Measured, and none of its points lie on it.
        assert_eq!(choose_moved(7, &[candidate(9, Some(0))]), Fate::Gone);
        // Measured on one, not on the other.
        assert_eq!(
            choose_moved(7, &[candidate(7, Some(24)), candidate(9, None)]),
            Fate::Gone
        );
    }
}
