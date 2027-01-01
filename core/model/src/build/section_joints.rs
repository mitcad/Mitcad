// SPDX-License-Identifier: MIT
//! The joints of members whose section is a region of a sketch follow that
//! sketch (mitcad#6248, GitHub #1883; `reference/build.md`, "A sketch's
//! region as a profile's section").
//!
//! A joint along sketch lines keeps both members' sections across their
//! lines on the members' edge frames (`edge_frame.rs`,
//! [`EdgeMeet`](crate::features::edge_frame::EdgeMeet)). When a section's
//! design is made again from its sketch ([`super::sketch_section`]), each
//! kept section of its members is worked out again here, in the same state,
//! so that the one recompute after it cuts the miters, stops the stems and
//! runs the butts at the new size; which side each end goes to stays.
//!
//! Where a member's section lies across its line is read from its joint on
//! its edge frame (the turn and the shift BUILD placed it with) and the edge
//! frame's offsets, never from where the member was last placed: a member
//! whose joint failed at the size before, or one after the timeline marker
//! while a sketch is edited, is worked out as well.
//!
//! An end cut to a face (mitcad#8196, `features/end_trim.rs`) keeps its
//! member's section too, in the member's own coordinates.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::{LibrarySourceDef, SourceId};
use crate::document::DocState;
use crate::features::derived_part::{bounds_of, configured, evaluate_source};
use crate::features::edge_frame::START;
use crate::features::{FeatureDef, FrameOverride, GeomRef, OccurrencePath};
use crate::ids::{ComponentUid, FeatureUid};
use crate::joints::{apply_override, frame, shifted_alignment};
use crate::kernel::{BoundingBox, Kernel};
use crate::parameters::ParamId;
use crate::recompute::Recomputed;
use crate::transform::Transform;

/// The mount frame of a section's design a member is placed by.
const END_A: &str = "end_a";

/// A member's section across its line, as the joints keep it.
struct Member {
    /// Its edge frame.
    frames: FeatureUid,
    /// The component of that frame: `occurrence` starts there.
    component: ComponentUid,
    occurrence: OccurrencePath,
    /// Its sketch line.
    edge: GeomRef,
    /// `[x min, x max, y min, y max]` in its line's frame, mm.
    section: [f64; 4],
}

/// The box of a section's member in its own coordinates, without end cuts:
/// its source evaluated at its default length (which lies along the line).
fn uncut_box<K: Kernel>(kernel: &K, source: &LibrarySourceDef) -> Option<BoundingBox> {
    let state = configured(source, None, &[]).ok()?;
    let evaluated = evaluate_source(kernel, &state).ok()?;
    bounds_of(kernel, &evaluated.bodies)
}

/// A section's box as an end cut to a face keeps it, `[x min, x max, y min,
/// y max]` in the member's own coordinates, mm.
fn section_box(bounds: &BoundingBox) -> [f64; 4] {
    [bounds.min[0], bounds.max[0], bounds.min[1], bounds.max[1]].map(|v| (v * 1e9).round() / 1e9)
}

/// A joint side's frame with its shift; None when its frame was changed in
/// another way.
fn shifted(side: &Transform, changed: Option<FrameOverride>) -> Option<Transform> {
    let Some(o) = changed else {
        return Some(*side);
    };
    let shift_alone = FrameOverride {
        shift: o.shift,
        ..FrameOverride::default()
    };
    if o != shift_alone {
        return None;
    }
    apply_override(side, &o).ok()
}

impl DocState {
    /// Works out again the sections the joints keep of the members of the
    /// sources `changed` (see the module). A member that is not placed as
    /// BUILD places one along a sketch line is left as it is.
    pub(super) fn refresh_section_joints<K: Kernel>(
        &mut self,
        kernel: &K,
        changed: &BTreeSet<SourceId>,
        result: &Recomputed<K::Shape>,
    ) {
        let joined = self.features.iter().any(|entry| match &entry.def {
            FeatureDef::EdgeFrame(def) => {
                def.meets().next().is_some() || def.trims().next().is_some()
            }
            FeatureDef::BoundLength(def) => def.trim.is_some(),
            _ => false,
        });
        if !joined {
            return;
        }
        let boxes: BTreeMap<SourceId, BoundingBox> = self
            .library_sources
            .iter()
            .filter(|source| changed.contains(&source.id))
            .filter_map(|source| Some((source.id, uncut_box(kernel, source)?)))
            .collect();
        let trimmed: Vec<(ComponentUid, [f64; 4])> = self
            .assembly
            .components
            .iter()
            .filter_map(|component| {
                let source = component.build.as_ref()?.source?;
                Some((component.uid, section_box(boxes.get(&source)?)))
            })
            .collect();
        for (component, section) in trimmed {
            self.edit_trim_member(component, &|member| member.section = section);
        }
        let members: Vec<Member> = self
            .assembly
            .components
            .iter()
            .filter_map(|component| {
                let record = component.build.as_ref()?;
                let bounds = boxes.get(&record.source?)?;
                self.section_member(record.joint?, bounds, result)
            })
            .collect();
        for slot in &mut self.features {
            let FeatureDef::EdgeFrame(def) = &slot.def else {
                continue;
            };
            let mut kept = def.clone();
            for meet in [&mut kept.start_meets, &mut kept.end_meets]
                .into_iter()
                .flatten()
            {
                for member in &members {
                    if member.frames == slot.uid {
                        meet.own = member.section;
                    }
                    if member.edge == meet.edge
                        && member.component == slot.component
                        && member.occurrence == def.occurrence
                    {
                        meet.section = member.section;
                    }
                }
            }
            if kept != *def {
                Arc::make_mut(slot).def = FeatureDef::EdgeFrame(kept);
            }
        }
    }

    /// The member the joint `joint` places along a sketch line, its section
    /// that of `bounds`, its uncut box in its own coordinates.
    fn section_member<S>(
        &self,
        joint: FeatureUid,
        bounds: &BoundingBox,
        result: &Recomputed<S>,
    ) -> Option<Member> {
        let FeatureDef::Joint(j) = &self.entry(joint)?.def else {
            return None;
        };
        let (
            GeomRef::Mount { name: own, .. },
            GeomRef::Mount {
                feature: frames,
                name: start,
            },
        ) = (&j.a.geometry, &j.b.geometry)
        else {
            return None;
        };
        let entry = self.entry(*frames)?;
        let FeatureDef::EdgeFrame(def) = &entry.def else {
            return None;
        };
        if own != END_A
            || start != START
            || j.a.direction.is_some()
            || j.b.direction.is_some()
            || !matches!(def.edge, GeomRef::SketchCurves { .. })
        {
            return None;
        }
        let value =
            |id: Option<ParamId>| id.and_then(|id| self.parameters.value(id)).unwrap_or(0.0);
        // Offsets measured from references are the joint's result.
        let offsets = if j.offset_from.is_empty() {
            [value(j.x_offset), value(j.y_offset), value(j.offset)]
        } else {
            result.joints.joints.get(&joint)?.offsets?
        };
        // The member in the axes of the edge frame's start: its end A (a
        // section's design has it at its origin, pointing out along -Z, x
        // along +X) on that frame, as the joint puts it.
        let end_a = frame([0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]);
        let placed = shifted(&Transform::IDENTITY, j.b.frame_override)?
            .after(&shifted_alignment(value(j.angle), offsets, j.flip))
            .after(&super::inverse(&shifted(&end_a, j.a.frame_override)?));
        // From the start frame to the line's own: x turns over with a
        // member run the other way, y (up) stays, and the frame lies off
        // the line by its offsets across it.
        let across = if def.reversed { -1.0 } else { 1.0 };
        let (inset, lift) = (value(def.inset), value(def.lift));
        let mut section = [
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ];
        for corner in bounds.corners() {
            let [px, py, _] = placed.apply_point(corner);
            let (x, y) = (across * (px + inset), py + lift);
            section = [
                section[0].min(x),
                section[1].max(x),
                section[2].min(y),
                section[3].max(y),
            ];
        }
        Some(Member {
            frames: *frames,
            component: entry.component,
            occurrence: def.occurrence.clone(),
            edge: def.edge.clone(),
            section: section.map(|v| (v * 1e9).round() / 1e9),
        })
    }
}
