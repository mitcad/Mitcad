// SPDX-License-Identifier: MIT
//! The bore a cosmetic taper pipe thread's cone was cut into (mitcad#7229).
//! The cone (`F3:thread_taper(F3:hole0.wall)`) takes the drilled wall along
//! the thread, the whole of it in a part thinner than the taper, so the
//! body alone does not tell how wide the hole was drilled: the feature that
//! cut the cone does. CAM finds the holes of a setup with it.

use super::threads::{TAPER, copy_under, find_face, made_from, unsplit};
use super::{CopiedHole, Document};
use crate::copied_faces::{copied, copies_between};
use crate::features::FeatureDef;
use crate::ids::FeatureUid;
use crate::kernel::{Cylinder, Kernel};
use crate::topo::FaceName;

/// The drilled wall a taper pipe thread's cone was cut into
/// ([`Document::coned_bore`]).
#[derive(Debug, Clone, PartialEq)]
pub struct ConedBore {
    /// The wall's name on the cone's body, without the numbers of pieces: a
    /// copy's cone has the copy of the wall.
    wall: FaceName,
    /// The radius it was drilled with; None where the features do not tell
    /// (a copy built with other values that is no longer round, a derived
    /// body).
    pub radius: Option<f64>,
}

impl ConedBore {
    /// Whether `face` is that wall, or a piece of what the cone left of it.
    pub fn is_wall(&self, face: &FaceName) -> bool {
        unsplit(face) == self.wall
    }
}

/// The face that `face` is a copy of, through copies of copies; itself when
/// it is no copy.
fn original(face: &FaceName) -> &FaceName {
    std::iter::successors(Some(face), |face| copied(face))
        .last()
        .unwrap_or(face)
}

impl<K: Kernel> Document<K> {
    /// The bore the cone `cone` of a cosmetic taper pipe thread was cut
    /// into: a tapped hole's, a Thread feature's, or a copy of either that a
    /// pattern, a mirror or a move made. None for any other face.
    pub fn coned_bore(&self, cone: &FaceName) -> Option<ConedBore> {
        let whole = unsplit(cone);
        let wall = copy_under(&whole, &[TAPER]).or_else(|| made_from(&whole, &[TAPER]).cloned())?;
        // The cone as it was cut, into the wall `face`.
        let cut = original(&whole);
        let radius = made_from(cut, &[TAPER]).and_then(|face| {
            let made = original(face);
            // That wall as it was; else, of a copy whose maker did not keep
            // it, the wall it is a copy of.
            let (drilled, from) = match self.wall_before_cone(cut.feature, face) {
                Some(drilled) => (drilled, face),
                None => (self.wall_before_cone(made.feature, made)?, made),
            };
            if wall == *from {
                return Some(drilled.radius);
            }
            let copy = self.copied_thread(from, &copies_between(&wall, from)?);
            Some(drilled.radius * self.drilled_wider(made.feature, &copy, &drilled)?)
        });
        Some(ConedBore { wall, radius })
    }

    /// The wall `face` before feature `by` cut a taper's cone into it.
    fn wall_before_cone(&self, by: FeatureUid, face: &FaceName) -> Option<Cylinder> {
        // A tapped hole makes its wall and threads it in one step, as a
        // pattern does its copies: they keep the wall as it was.
        let kept = self
            .feature_result(face.feature)
            .and_then(|result| result.output.as_deref())
            .and_then(|output| {
                let walls = &output.threaded_walls;
                walls.iter().find(|wall| unsplit(&wall.wall) == *face)
            });
        if let Some(wall) = kept {
            return Some(wall.cylinder);
        }
        // A Thread feature's is on the body it was given.
        let kernel = self.kernel();
        self.bodies_set_by(by).into_iter().find_map(|body| {
            let before = self.body_before(by, body)?;
            let found = find_face(kernel, before, self.cut_walls_on(body), face)?;
            kernel.face_cylinder(before, &found).ok()
        })
    }

    /// How many times as wide as the wall `drilled` feature `made` made its
    /// copy `copy` is: scaled, or a hole drilled with other values.
    fn drilled_wider(
        &self,
        made: FeatureUid,
        copy: &CopiedHole,
        drilled: &Cylinder,
    ) -> Option<f64> {
        let (across, _) = copy.stretch(|| Some(drilled.axis.direction))?;
        let values = match (copy.values(), self.feature(made).map(|entry| &entry.def)) {
            (Some(values), Some(FeatureDef::Hole(hole))) => {
                values.value(hole.diameter)? / self.parameters().value(hole.diameter)?
            }
            _ => 1.0,
        };
        Some(across * copy.factor() * values)
    }
}
