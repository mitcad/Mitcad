// SPDX-License-Identifier: MIT
//! Analyses show what they showed after Move Features into a Component took
//! what they are placed on into a component that is placed otherwise
//! (mitcad#6520). The geometry is where it was in the design, but built in
//! other coordinates, and two things that an analysis reads start from
//! those: the sense of the axis of a round face or a circular edge (along
//! its largest component), and where a section through such an axis starts
//! its turn about it ([`Document::section_pick`]). The section's angle, its
//! side and its distance, and the side of a draft's or an accessibility
//! analysis' direction, are written anew from where the plane and the axis
//! were and where they are.

use std::collections::BTreeSet;

use mitcad_vec3::{cross, dot};

use super::analysis_references::MovedAnalysis;
use super::{AnalysisDef, Document, SectionAnalysis};
use crate::datum::{DatumAxis, DatumPlane, Vec3};
use crate::features::geom_ref::GeomRef;
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::transform::Transform;

/// Radians and cosines closer than this are the same.
const SAME: f64 = 1e-9;

/// Where the plane or the direction of an analysis is in the design.
#[doc(hidden)]
pub enum Held {
    Section(HeldSection),
    /// A draft's pull or the direction a tool comes from, before Flip.
    Direction(Vec3),
}

#[doc(hidden)]
pub struct HeldSection {
    /// Before the section's angle, distance and flip.
    plane: DatumPlane,
    /// The axis the plane was made through, which it turns about without an
    /// axis of its own.
    own_axis: Option<DatumAxis>,
    axis: Option<DatumAxis>,
}

impl HeldSection {
    /// The settings that cut at `self`, the plane and the axis being `now`.
    fn hold(&self, now: &Self, section: &mut SectionAnalysis) {
        let (was_normal, normal) = (self.plane.normal(), now.plane.normal());
        if let (None, Some(was), Some(axis)) = (&now.axis, &self.own_axis, &now.own_axis) {
            // Turned about the axis it contains, from another start.
            let Some(turn) = Transform::rotation(was.origin, was.direction, section.angle) else {
                return;
            };
            let wanted = turn.apply_vector(was_normal);
            let angle = dot(cross(normal, wanted), axis.direction).atan2(dot(normal, wanted));
            let (sin, cos) = (angle - section.angle).sin_cos();
            if sin.abs() > SAME || cos < 0.0 {
                section.angle = angle;
            }
            return;
        }
        if let (Some(was), Some(axis)) = (&self.axis, &now.axis)
            && dot(was.direction, axis.direction) < 0.0
            && section.angle != 0.0
        {
            section.angle = -section.angle;
        }
        let same = dot(was_normal, normal);
        if same < SAME - 1.0 {
            section.flip = !section.flip;
            if section.offset != 0.0 {
                section.offset = -section.offset;
            }
        } else if same < 1.0 - SAME {
            // Through the axis of a round face, but turned about another
            // axis: no angle about that one gives the plane it was.
            section.plane = GeomRef::FixedPlane {
                origin: self.plane.origin,
                normal: was_normal,
                x_axis: Some(self.plane.x_axis),
            };
            section.occurrence = None;
        }
    }
}

impl<K: Kernel> Document<K> {
    /// Where the plane or the direction of an analysis is now; None when it
    /// has none that depends on coordinates, or it is not there.
    fn held(&self, def: &AnalysisDef) -> Option<Held> {
        let direction = |reference: &Option<GeomRef>, occurrence| {
            let direction = self.pull_direction(reference.as_ref()?, occurrence);
            direction.ok().map(Held::Direction)
        };
        match def {
            AnalysisDef::Section(section) => {
                let (plane, own_axis) = self
                    .section_pick(&section.plane, section.occurrence.as_ref())
                    .ok()?;
                Some(Held::Section(HeldSection {
                    plane,
                    own_axis,
                    axis: self.section_axis(section).ok()?,
                }))
            }
            AnalysisDef::Draft(draft) => direction(&draft.pull, draft.occurrence.as_ref()),
            AnalysisDef::Manufacturing(check) => direction(&check.pull, check.occurrence.as_ref()),
            AnalysisDef::Accessibility(access) => {
                direction(&access.direction, access.occurrence.as_ref())
            }
            _ => None,
        }
    }

    /// The analyses placed on `features` and `bodies`, by their place in the
    /// list, for [`Document::hold_analyses`].
    #[doc(hidden)]
    pub fn analyses_on(
        &self,
        features: &BTreeSet<FeatureUid>,
        bodies: &[BodyUid],
    ) -> Vec<(usize, Held)> {
        let moved = MovedAnalysis {
            features,
            bodies,
            to: &|_| None,
        };
        self.analyses()
            .iter()
            .enumerate()
            .filter(|(_, analysis)| {
                let mut def = analysis.def.clone();
                let placed = def.placed_geometry_mut();
                placed.iter().any(|on| moved.moves(on.about()))
            })
            .filter_map(|(i, analysis)| Some((i, self.held(&analysis.def)?)))
            .collect()
    }

    /// Keeps `analyses` where they were after what they are placed on was
    /// built in the coordinates of another component. Part of the move's
    /// undo step, as [`Document::hold_images`].
    #[doc(hidden)]
    pub fn hold_analyses(&mut self, analyses: &[(usize, Held)]) {
        for (i, was) in analyses {
            let Some(now) = self.state.analyses.get(*i).and_then(|a| self.held(&a.def)) else {
                continue;
            };
            let def = &mut self.state.analyses[*i].def;
            match (def, was, &now) {
                (AnalysisDef::Section(section), Held::Section(was), Held::Section(now)) => {
                    was.hold(now, section);
                }
                (AnalysisDef::Draft(draft), Held::Direction(was), Held::Direction(now)) => {
                    draft.flip ^= dot(*was, *now) < 0.0;
                }
                (AnalysisDef::Manufacturing(check), Held::Direction(was), Held::Direction(now)) => {
                    check.flip ^= dot(*was, *now) < 0.0;
                }
                (
                    AnalysisDef::Accessibility(access),
                    Held::Direction(was),
                    Held::Direction(now),
                ) => {
                    access.flip ^= dot(*was, *now) < 0.0;
                }
                _ => {}
            }
        }
    }
}
