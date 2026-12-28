// SPDX-License-Identifier: MIT
//! Commands and views of joints (mitcad#55; the kinematics are in
//! `crate::joints`, the features in `features/joint.rs`): joints, as-built
//! joints that record where their occurrences are, rigid groups, the
//! joints' state and degrees of freedom at the marker, driving their
//! motions and dragging occurrences while they hold.

use std::collections::{BTreeMap, BTreeSet};

use super::{Added, Document, ModelError, PreviewReport, invalid};
use crate::assembly::{inverse, solved_placement};
use crate::contact::{ContactHit, ContactPairs, sweep};
use crate::datum::Vec3;
use crate::features::{AsBuiltJointDef, FeatureDef, ValueInput};
use crate::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use crate::joints::{DragTarget, Dragged, JointResult, Motion, drag, path_component};
use crate::kernel::Kernel;
// The joint origins and constraint rows before they are added (mitcad#778).
use crate::constraints::{
    Geo, RowCheck, RowReference, RowTypeCheck, constraint_fits, fitting_types, measures,
    resolve_geo,
};
use crate::features::{FrameOverride, GeomRef, JointOrigin, OccurrencePath, OriginDirection};
use crate::joints::{OriginFrame, joint_origin_frame};

/// The largest step (mm) of the grabbed point between two samples of a
/// drag checked against the contact sets, and the most samples.
const DRAG_STEP: f64 = 2.0;
const DRAG_SAMPLES: usize = 16;

/// What [`Document::drive_joint`] did.
#[derive(Debug, Clone, PartialEq)]
pub struct Driven {
    /// The parameters it created.
    pub parameters: Vec<String>,
    /// The contact that stopped the joint short of the values (mitcad#454)
    /// and how far it went toward them, 0 to 1.
    pub contact: Option<(ContactHit, f64)>,
}

/// What a drive makes of the joint, before it is kept or previewed.
struct DrivePlan {
    /// The joint's definition with its driven position.
    def: FeatureDef<ValueInput>,
    /// The motions driven: those linked to them follow.
    driven: Vec<(FeatureUid, Motion)>,
    name: String,
    contact: Option<(ContactHit, f64)>,
}

/// One frame of [`Document::joint_poses`] (mitcad#1701).
#[derive(Debug, Clone, PartialEq)]
pub struct JointPose {
    /// The occurrences placed elsewhere in the design than the document
    /// places them: each path from the root with its placement in the
    /// design (an occurrence inside a moved one too).
    pub placements: Vec<(Vec<OccurrenceUid>, crate::transform::Transform)>,
    /// Per joint of the component, its motions' values.
    pub values: BTreeMap<FeatureUid, BTreeMap<Motion, f64>>,
}

impl<K: Kernel> Document<K> {
    /// What a joint or as-built joint did in the last recompute; None when
    /// it failed, is suppressed or after the marker.
    pub fn joint_result(&self, uid: FeatureUid) -> Option<&JointResult> {
        self.result.joints.joints.get(&uid)
    }

    /// What a constraint set did in the last recompute (mitcad#148); None
    /// when it failed, is suppressed or after the marker.
    pub fn constraint_result(
        &self,
        uid: FeatureUid,
    ) -> Option<&crate::constraints::ConstraintSetResult> {
        self.result.joints.constraints.get(&uid)
    }

    /// The rigid groups in effect at the marker: feature, component and
    /// occurrences.
    pub fn rigid_groups(&self) -> &[(FeatureUid, ComponentUid, Vec<OccurrenceUid>)] {
        &self.result.joints.groups
    }

    /// Whether a rigid group is in effect at the marker: one of
    /// [`Document::rigid_groups`], or a group of the parts of Flexible
    /// placements (mitcad#4009).
    pub fn rigid_group_in_effect(&self, uid: FeatureUid) -> bool {
        let joints = &self.result.joints;
        joints.groups.iter().any(|(g, _, _)| *g == uid)
            || joints.flex_groups.iter().any(|(g, _, _, _)| *g == uid)
    }

    /// The joints, rigid groups and constraint rows in effect at the
    /// marker, as the joint solver takes them (the URDF export walks them,
    /// mitcad#2100).
    #[doc(hidden)]
    pub fn joints_state(&self) -> &crate::joints::JointsState {
        &self.result.joints
    }

    /// Adds an as-built joint to `component` (the active one when None):
    /// with `relative` left out, it records where `a` is in `b`'s
    /// coordinates at the marker (paths from `component`: the product of
    /// their placements is in its coordinates).
    pub fn add_as_built_joint(
        &mut self,
        def: &AsBuiltJointDef<ValueInput>,
        name: Option<&str>,
        component: Option<ComponentUid>,
    ) -> Result<Added, ModelError> {
        let component = component.unwrap_or(self.state.assembly.active);
        let a = &self.state.assembly;
        for (label, path) in [("a", &def.a.0), ("b", &def.b.0)] {
            path_component(a, component, path).map_err(|e| invalid(format!("{label}: {e}")))?;
        }
        let mut def = def.clone();
        if def.relative.is_none() {
            let pa = self.path_transform(&def.a.0);
            let pb = self.path_transform(&def.b.0);
            def.relative = Some(inverse(&pb).after(&pa));
        }
        self.add_feature_to(&FeatureDef::AsBuiltJoint(def), name, Some(component))
    }

    /// `def` with a rigid group's members recorded where they are at the
    /// marker (mitcad#2946): each member after the first in the first's
    /// coordinates, which the group then holds. A definition that gives
    /// them keeps them; an edit (`editing`, the group's uid) of the same
    /// members in the same order keeps those the group has.
    #[doc(hidden)]
    pub fn with_group_placements<'d>(
        &self,
        def: &'d FeatureDef<ValueInput>,
        editing: Option<FeatureUid>,
    ) -> std::borrow::Cow<'d, FeatureDef<ValueInput>> {
        let FeatureDef::RigidGroup(group) = def else {
            return std::borrow::Cow::Borrowed(def);
        };
        if group.relative.is_some() || group.occurrences.len() < 2 {
            return std::borrow::Cow::Borrowed(def);
        }
        let mut group = group.clone();
        let kept = editing
            .and_then(|uid| self.state.entry(uid))
            .and_then(|entry| match &entry.def {
                FeatureDef::RigidGroup(old) if old.occurrences == group.occurrences => {
                    old.relative.clone()
                }
                _ => None,
            });
        // Each member by its path: the parts of Flexible placements where
        // that chain has them (mitcad#4009).
        group.relative = Some(kept.unwrap_or_else(|| {
            let first = inverse(&self.path_transform(&group.occurrences[0].0));
            group.occurrences[1..]
                .iter()
                .map(|p| first.after(&self.path_transform(&p.0)))
                .collect()
        }));
        std::borrow::Cow::Owned(FeatureDef::RigidGroup(group))
    }

    /// A joint feature's definition with its parameters by name, to edit.
    fn joint_input(&self, uid: FeatureUid) -> Result<FeatureDef<ValueInput>, ModelError> {
        super::motion::joint_def(&self.state, uid)
    }

    /// Drives a joint's free motions: each value (mm, angles; parameters and
    /// expressions allowed) is stored as the joint's position and the
    /// motion is held there; None takes the position away (the rest value,
    /// else free). With contact sets (mitcad#454) the joint moves from
    /// where it is toward the values and stops at the first contact: the
    /// positions are then where it stopped (numbers). One undo step.
    pub fn drive_joint(
        &mut self,
        uid: FeatureUid,
        values: &BTreeMap<Motion, Option<ValueInput>>,
    ) -> Result<Driven, ModelError> {
        let plan = self.drive_plan(uid, values)?;
        // Motion along a joint is not asked about as a move off assembly
        // constraints (mitcad#5818).
        let parameters = self.with_constraint_breaks_allowed(|doc| {
            doc.apply(|state| {
                let created = state.edit_feature(uid, &plan.def)?;
                state.release_linked(&plan.driven)?;
                Ok((format!("Drive {}", plan.name), created))
            })
        })?;
        Ok(Driven {
            parameters,
            contact: plan.contact,
        })
    }

    /// The preview of [`Document::drive_joint`] (mitcad#7018): where it
    /// puts the occurrences, its refusals, and the contact that stops it.
    /// The design stays as it is, with no undo step.
    pub fn preview_drive_joint(
        &mut self,
        uid: FeatureUid,
        values: &BTreeMap<Motion, Option<ValueInput>>,
    ) -> Result<(PreviewReport, Option<(ContactHit, f64)>), ModelError> {
        let plan = self.drive_plan(uid, values)?;
        let mut state = self.state.clone();
        state.edit_feature(uid, &plan.def)?;
        state.release_linked(&plan.driven)?;
        // Carriages that move together, as an edit moves them
        // (mitcad#2274).
        state.lead_followed_edits(&self.state, &self.result)?;
        let mut report = self.preview_state(state, uid)?;
        if let Some(preview) = &self.preview {
            let mut next = preview.state.clone();
            match next.take_followed_offsets(&preview.result, &self.result.joints) {
                Ok(true) => report = self.preview_state(next, uid)?,
                Ok(false) => {}
                Err(error) => {
                    self.clear_preview();
                    return Err(error);
                }
            }
        }
        Ok((report, plan.contact))
    }

    /// A joint in the preview shown: its frames and values there.
    pub fn preview_joint_result(&self, uid: FeatureUid) -> Option<&JointResult> {
        self.preview.as_ref()?.result.joints.joints.get(&uid)
    }

    /// What driving a joint to `values` makes of its definition
    /// ([`Document::drive_joint`]). Changes nothing.
    fn drive_plan(
        &mut self,
        uid: FeatureUid,
        values: &BTreeMap<Motion, Option<ValueInput>>,
    ) -> Result<DrivePlan, ModelError> {
        let mut def = self.joint_input(uid)?;
        // A kept move along the joint (mitcad#5279): not in Play, nor under
        // a policy that keeps no moves.
        if let Some(entry) = self.state.entry(uid) {
            self.check_movement(entry.component, crate::policy::Movement::Joints)?;
        }
        // A cam's follower follows the cam (mitcad#466).
        for (motion, value) in values {
            if value.is_none() {
                continue;
            }
            for f in self.state.features.iter().filter(|f| !f.suppressed) {
                if let FeatureDef::MotionLink(l) = &f.def
                    && matches!(l.coupling, crate::features::Coupling::Cam { .. })
                    && l.b.joint == uid
                    && l.b.motion == *motion
                {
                    let cam = self
                        .state
                        .entry(l.a.joint)
                        .map_or_else(|| l.a.joint.to_string(), |e| e.name.clone());
                    return Err(invalid(format!(
                        "{motion} follows the cam of {}: drive {cam} instead",
                        f.name
                    )));
                }
            }
        }
        // Where the given values take it.
        let mut to = BTreeMap::new();
        for (motion, value) in values {
            if let Some(v) = value {
                to.insert(*motion, self.motion_value(v, *motion)?);
            }
        }
        let mut contact = None;
        if !to.is_empty() && self.has_contact_pairs() {
            let outcome = self.drive_to(&BTreeMap::from([(uid, to)]))?;
            if outcome.contact.is_some() {
                contact = outcome.contact.map(|hit| (hit, outcome.fraction));
                let reached = outcome.values.get(&uid).cloned().unwrap_or_default();
                let position = match &mut def {
                    FeatureDef::Joint(j) => &mut j.position,
                    FeatureDef::AsBuiltJoint(j) => &mut j.position,
                    _ => unreachable!("a joint"),
                };
                for (motion, v) in reached {
                    position.insert(motion, ValueInput::Number(v));
                }
            }
        }
        let position = match &mut def {
            FeatureDef::Joint(j) => &mut j.position,
            FeatureDef::AsBuiltJoint(j) => &mut j.position,
            _ => unreachable!("a joint"),
        };
        for (motion, value) in values {
            match value {
                Some(v) if contact.is_none() => {
                    position.insert(*motion, v.clone());
                }
                Some(_) => {}
                None => {
                    position.remove(motion);
                }
            };
        }
        let entry = self.state.entry(uid).expect("found");
        self.state.editable(entry.component)?;
        let name = entry.name.clone();
        // The motions linked to the driven ones follow them (mitcad#466).
        let driven: Vec<(FeatureUid, Motion)> = values
            .iter()
            .filter(|(_, v)| v.is_some())
            .map(|(m, _)| (uid, *m))
            .collect();
        Ok(DrivePlan {
            def,
            driven,
            name,
            contact,
        })
    }

    /// Where dragging `occurrence` would put the occurrences of its parent
    /// component: `grab` (in the parent's coordinates, the occurrence's
    /// origin when None) pulled toward `target` while the joints in effect
    /// at the marker hold, the other occurrences moving as little as
    /// possible. Driven motions follow like free ones, but those of the
    /// joints BUILD placed its parts with (mitcad#2088): a part BUILD placed
    /// does not drag, and its joint keeps its Offset while another part
    /// drags (a carriage's slide is the exception, within its limits).
    /// Changes nothing.
    pub fn joint_drag(
        &self,
        occurrence: OccurrenceUid,
        grab: Option<Vec3>,
        target: Vec3,
    ) -> Result<Dragged, ModelError> {
        self.joint_drag_at(&[occurrence], grab, target)
    }

    /// [`Document::joint_drag`] of the occurrence a path from the root
    /// ends in: one inside a flexible occurrence that its joints move
    /// (mitcad#1793) is dragged in the flexible occurrence's parent, for
    /// that occurrence alone (`grab` and `target` still in its own
    /// parent's coordinates).
    pub fn joint_drag_at(
        &self,
        path: &[OccurrenceUid],
        grab: Option<Vec3>,
        target: Vec3,
    ) -> Result<Dragged, ModelError> {
        self.joint_drag_from(path, grab, None, target)
    }

    /// [`Document::joint_drag_at`] with the contact sets checked from
    /// `from` on (mitcad#3048): the point the grabbed point was last pulled
    /// to without a contact (the previous preview's `reached` of the same
    /// drag, in the parent's coordinates), the grabbed point when None. The
    /// motion is sampled from there to `target`, so that each mouse move
    /// and the release check only the way since the last preview. Pairs
    /// that pass through each other where the drag starts (at the marker's
    /// placements) are still left out. With a job's monitor, a cancel stops
    /// the check between its samples and inside the kernel's overlap
    /// ([`ModelError::Cancelled`]). Changes nothing.
    pub fn joint_drag_from(
        &self,
        path: &[OccurrenceUid],
        grab: Option<Vec3>,
        from: Option<Vec3>,
        target: Vec3,
    ) -> Result<Dragged, ModelError> {
        self.joint_drag_toward(path, grab, from, DragTarget::Point(target))
    }

    /// [`Document::joint_drag_from`] toward a point or the pointer's ray
    /// (mitcad#4053, [`DragTarget::Ray`], in the parent's coordinates):
    /// toward a ray, the grabbed point goes where the joints let it lie
    /// nearest the ray, so that it stays under the pointer where they let
    /// it (a planar joint: where the ray crosses the plane it moves in; a
    /// slider: the point of its line nearest the ray; a turn: the angle
    /// whose point lies nearest the ray; a ray along the plane moves it
    /// across the ray only). The answer's `reached` is where the grabbed
    /// point went; with contact sets, the way there from `from` is checked
    /// as a drag toward that point, and a contact stops it short of there.
    /// Changes nothing.
    pub fn joint_drag_toward(
        &self,
        path: &[OccurrenceUid],
        grab: Option<Vec3>,
        from: Option<Vec3>,
        target: DragTarget,
    ) -> Result<Dragged, ModelError> {
        let occurrence = *path
            .last()
            .ok_or_else(|| invalid("no occurrence to drag"))?;
        self.state.require_occurrence(occurrence)?;
        // A part BUILD placed moves with Placement (mitcad#2088).
        if let Some(message) = self.build_drag_refusal(occurrence) {
            return Err(invalid(message));
        }
        let held = self.build_held_joints();
        let prefix = &path[..path.len() - 1];
        let grab = grab.unwrap_or_else(|| {
            self.placement_after(prefix, occurrence)
                .map_or([0.0; 3], |p| p.translation)
        });
        let from = from.unwrap_or(grab);
        if !grab.iter().chain(&from).all(|v| v.is_finite()) {
            return Err(invalid("the points must be finite"));
        }
        match target {
            DragTarget::Point(_) if !target.is_valid() => {
                return Err(invalid("the points must be finite"));
            }
            DragTarget::Ray { .. } if !target.is_valid() => {
                return Err(invalid("the ray must be finite and have a direction"));
            }
            _ => {}
        }
        // A drag starts where the occurrences are shown (mitcad#3345): where
        // joints or constraint rows it holds do not hold there (a later
        // constraint moved a side of an earlier joint off it), its first
        // move would jump to another pose of the joints. Refused instead,
        // naming them; nothing moves.
        let conflict = crate::joints::drag_start_conflict(
            &self.state.assembly,
            &self.result.joints,
            &self.result.placements,
            path,
            grab,
            &held,
        )
        .map_err(invalid)?;
        if !conflict.is_empty() {
            return Err(invalid(drag_start_refusal(
                &self.state,
                occurrence,
                &conflict,
            )));
        }
        let solve = |toward: DragTarget| {
            drag(
                &self.state.assembly,
                &self.result.joints,
                &self.result.placements,
                path,
                grab,
                toward,
                &held,
            )
            .map_err(invalid)
        };
        // Toward the pointer's ray (mitcad#4053): the point the grabbed
        // point goes to is where the joints let it lie nearest the ray; the
        // way there is sampled as a drag toward that point.
        let (target, whole) = match target {
            DragTarget::Point(target) => (target, None),
            DragTarget::Ray { .. } => {
                let whole = solve(target)?;
                (whole.reached.unwrap_or(grab), Some(whole))
            }
        };
        let drag_to = |t: f64| {
            if t >= 1.0
                && let Some(whole) = &whole
            {
                return Ok(whole.clone());
            }
            let at: Vec3 = std::array::from_fn(|i| from[i] + (target[i] - from[i]) * t);
            solve(DragTarget::Point(at)).map(|mut dragged| {
                dragged.reached = Some(at);
                dragged
            })
        };
        // Contact sets (mitcad#454): the drag stops where bodies touch.
        let pairs = ContactPairs::new(&self.kernel, &self.state, &self.result);
        if pairs.is_empty() {
            return drag_to(1.0);
        }
        // A cancel of the job (the progress dialog's, or a preview given up
        // for a newer one) stops the check (mitcad#3048).
        let monitor = self.monitor();
        let cancelled = || monitor.is_some_and(|m| m.is_cancelled());
        let overlapping = |placements: &BTreeMap<OccurrenceUid, crate::transform::Transform>,
                           flexed: &crate::joints::Flexed,
                           asked: &dyn Fn(usize) -> bool|
         -> Result<Vec<(usize, f64)>, ModelError> {
            let ask = || pairs.overlapping_where(&self.kernel, placements, flexed, asked);
            let found = match monitor {
                Some(m) => self.kernel.interruptible(m, ask),
                None => ask(),
            };
            found.map_err(|e| {
                if cancelled() {
                    ModelError::Cancelled
                } else {
                    invalid(format!("contact check: {e}"))
                }
            })
        };
        // Whether each pair passes through each other where the drag starts
        // (those that do are left out), asked only of the pairs that pass
        // through each other at a sample: a clear way asks nothing more.
        let mut at_start: BTreeMap<usize, bool> = BTreeMap::new();
        let distance = (0..3)
            .map(|i| (target[i] - from[i]).powi(2))
            .sum::<f64>()
            .sqrt();
        let samples = ((distance / DRAG_STEP).ceil() as usize).clamp(1, DRAG_SAMPLES);
        let stop = sweep(
            samples,
            |t| -> Result<(Dragged, Option<ContactHit>), ModelError> {
                if cancelled() {
                    return Err(ModelError::Cancelled);
                }
                // For tests: a step of a job that evaluates no features.
                if let Some(m) = monitor {
                    m.test_pause();
                }
                let dragged = drag_to(t)?;
                let mut placements = self.result.placements.clone();
                placements.extend(dragged.placements.iter().copied());
                let mut flexed = self.result.joints.flexed.clone();
                flexed.extend(dragged.flexed.iter().cloned());
                let found = overlapping(&placements, &flexed, &|p| {
                    !at_start.get(&p).copied().unwrap_or(false)
                })?;
                let unknown: BTreeSet<usize> = found
                    .iter()
                    .map(|(p, _)| *p)
                    .filter(|p| !at_start.contains_key(p))
                    .collect();
                if !unknown.is_empty() {
                    let before =
                        overlapping(&self.result.placements, &self.result.joints.flexed, &|p| {
                            unknown.contains(&p)
                        })?;
                    for p in unknown {
                        at_start.insert(p, before.iter().any(|(q, _)| *q == p));
                    }
                }
                let deepest = found
                    .into_iter()
                    .filter(|(p, _)| !at_start.get(p).copied().unwrap_or(false))
                    .max_by(|a, b| a.1.total_cmp(&b.1));
                Ok((dragged, deepest.map(|(p, v)| pairs.hit(p, v))))
            },
        )?;
        let mut dragged = stop.pose;
        dragged.contact = stop.hit;
        Ok(dragged)
    }

    /// Where a drag ([`Document::joint_drag_at`]) shows the occurrences:
    /// those it places elsewhere in the design than the document does, each
    /// path from the root with its placement in the design (an occurrence
    /// inside a moved one too; inside flexible ones where the drag puts
    /// them, mitcad#1793).
    pub fn dragged_in_design(
        &self,
        dragged: &Dragged,
    ) -> Vec<(Vec<OccurrenceUid>, crate::transform::Transform)> {
        let mut placements = self.result.placements.clone();
        placements.extend(dragged.placements.iter().copied());
        let mut flexed = self.result.joints.flexed.clone();
        flexed.extend(dragged.flexed.iter().cloned());
        self.moved_placements(&self.state, &placements, &flexed)
    }

    /// Animate Joint's frames (mitcad#1701): where `motion` of `joint`
    /// driven to each of `values` in turn puts the occurrences, as a drag
    /// puts them (the joint solver on the placements at the marker, each
    /// frame from the one before; no recompute, the shapes as they are).
    /// Per frame the occurrences placed elsewhere in the design than the
    /// document places them (paths from the root and placements in the
    /// design, as a preview's `placements`) and the joints' values.
    /// Refused where only a recompute shows the motion: with contact sets
    /// (their checks need the bodies), and when joints of other components
    /// hold occurrences inside the ones that move. Changes nothing.
    pub fn joint_poses(
        &self,
        joint: FeatureUid,
        motion: Motion,
        values: &[f64],
    ) -> Result<Vec<JointPose>, ModelError> {
        self.joint_poses_in(joint, None, motion, values)
    }

    /// [`Document::joint_poses`] of a joint inside a flexible `occurrence`
    /// (mitcad#1805), for it alone: a joint of its component, or of a
    /// flexible occurrence nested in it, driven as `drive_joint` with that
    /// occurrence drives it, solved in the occurrence's parent with the
    /// occurrence held; the values per frame are the occurrence's joints'.
    /// Without an occurrence, the joint's own.
    pub fn joint_poses_in(
        &self,
        joint: FeatureUid,
        occurrence: Option<OccurrenceUid>,
        motion: Motion,
        values: &[f64],
    ) -> Result<Vec<JointPose>, ModelError> {
        super::motion::joint_def(&self.state, joint)?;
        if self.has_contact_pairs() {
            return Err(invalid(
                "contact sets apply: only a recompute checks where the bodies touch",
            ));
        }
        let within = match occurrence {
            None => Vec::new(),
            Some(o) => {
                let name = self.state.assembly.occurrence_name(o);
                let joint_name = self
                    .feature(joint)
                    .map_or_else(String::new, |f| f.name.clone());
                if !self.is_flexible(o) {
                    return Err(invalid(format!(
                        "{name} is not flexible: make it Flexible to animate {joint_name} in it \
                         alone"
                    )));
                }
                self.flexible_chain(o, joint)
                    .ok_or_else(|| invalid(format!("{joint_name} does not move inside {name}")))?
            }
        };
        let component = self
            .result
            .joints
            .active
            .iter()
            .find(|j| j.uid == joint && j.row.is_none() && j.under == within)
            .map(|j| j.component)
            .ok_or_else(|| invalid("the joint is not in effect at the marker"))?;
        // Joints of other components that hold occurrences inside this
        // component's are solved by a recompute only.
        let inside = |path: &[OccurrenceUid]| {
            path.iter().skip(1).any(|o| {
                self.state
                    .assembly
                    .occurrence(*o)
                    .is_some_and(|o| o.parent == component)
            })
        };
        if self
            .result
            .joints
            .active
            .iter()
            .any(|j| j.component != component && (inside(&j.a) || inside(&j.b)))
        {
            return Err(invalid(
                "joints of other components hold occurrences that move: only a recompute \
                 solves them",
            ));
        }
        let frames = crate::joints::poses(
            &self.state.assembly,
            &self.result.joints,
            &self.result.placements,
            joint,
            &within,
            motion,
            values,
        )
        .map_err(invalid)?;
        Ok(frames
            .into_iter()
            .map(|mut frame| {
                let placements: BTreeMap<OccurrenceUid, crate::transform::Transform> =
                    frame.placements.into_iter().collect();
                let flexed: crate::joints::Flexed = frame.flexed.into_iter().collect();
                // Inside a flexible occurrence, its joints' values there.
                let values = match within.first() {
                    Some(o) => frame.flex_values.remove(o).unwrap_or_default(),
                    None => frame.values,
                };
                JointPose {
                    placements: self.moved_placements(&self.state, &placements, &flexed),
                    values,
                }
            })
            .collect())
    }

    /// Drags `occurrence` (see [`Document::joint_drag`]) and keeps the
    /// result: the moved occurrences' own placements become where the drag
    /// put them, each made a rotation and a translation, and the joints'
    /// driven motions are driven to their new values. One undo step; a
    /// placement with no rotation near it moves nothing, and so does a
    /// drag after which a joint that held would fail in the timeline
    /// (mitcad#1666).
    ///
    /// A motion that returns on release (mitcad#2812, the limit's
    /// `return_on_release`) goes back to its rest value instead: the drag
    /// keeps no position for it and takes away one the joint had. A drag
    /// that moved nothing but such motions leaves the occurrences'
    /// placements as they were (no undo step when nothing changes); the
    /// answer's values are then the rest values and its placements empty.
    pub fn drag_occurrence(
        &mut self,
        occurrence: OccurrenceUid,
        grab: Option<Vec3>,
        target: Vec3,
    ) -> Result<Dragged, ModelError> {
        self.drag_occurrence_at(&[occurrence], grab, target)
    }

    /// [`Document::drag_occurrence`] of the occurrence a path from the root
    /// ends in ([`Document::joint_drag_at`]): the joints of a flexible
    /// occurrence's component that the drag moved keep their new values as
    /// that occurrence's own (mitcad#1793), driven ones as its positions,
    /// free ones as where they start; the component's design stays.
    pub fn drag_occurrence_at(
        &mut self,
        path: &[OccurrenceUid],
        grab: Option<Vec3>,
        target: Vec3,
    ) -> Result<Dragged, ModelError> {
        self.drag_occurrence_from(path, grab, None, target)
    }

    /// [`Document::drag_occurrence_at`] with the contact sets checked from
    /// `from` on ([`Document::joint_drag_from`], mitcad#3048: the release
    /// of a drag checks only the way since its last preview). A cancel
    /// during the check changes nothing.
    pub fn drag_occurrence_from(
        &mut self,
        path: &[OccurrenceUid],
        grab: Option<Vec3>,
        from: Option<Vec3>,
        target: Vec3,
    ) -> Result<Dragged, ModelError> {
        self.drag_occurrence_toward(path, grab, from, DragTarget::Point(target))
    }

    /// [`Document::drag_occurrence_from`] toward a point or the pointer's
    /// ray ([`Document::joint_drag_toward`], mitcad#4053): the release of a
    /// drag that follows the pointer keeps where the grabbed point lies
    /// nearest the ray.
    pub fn drag_occurrence_toward(
        &mut self,
        path: &[OccurrenceUid],
        grab: Option<Vec3>,
        from: Option<Vec3>,
        target: DragTarget,
    ) -> Result<Dragged, ModelError> {
        // A kept move along joints (mitcad#5279): not in Play, nor under a
        // policy that keeps no moves, of the component that holds it.
        if let Some(parent) = path
            .last()
            .and_then(|o| self.state.assembly.occurrence(*o))
            .map(|o| o.parent)
        {
            self.check_movement(parent, crate::policy::Movement::Joints)?;
        }
        let mut dragged = self.joint_drag_toward(path, grab, from, target)?;
        // Released where it started (mitcad#7378): nothing is kept, and no
        // undo step is made.
        let still = |now: Option<crate::transform::Transform>, to: &crate::transform::Transform| {
            now.is_some_and(|now| super::pose_history::same_place(&now, to))
        };
        if dragged
            .placements
            .iter()
            .all(|(o, to)| still(self.placement(*o), to))
            && dragged.flexed.iter().all(|((chain, part), to)| {
                let now = crate::joints::flexed_step(&self.result.joints.flexed, chain, *part);
                still(now.or_else(|| self.placement(*part)), to)
            })
        {
            dragged.placements.clear();
            dragged.flexed.clear();
            return Ok(dragged);
        }
        let occurrence = *path.last().expect("a path to drag");
        let mut edits = Vec::new();
        let changed = |v: f64, was: f64| (v - was).abs() > 1e-12 * (1.0 + v.abs());
        // A carriage that follows another (mitcad#2274) takes its offset
        // from its leader's in this step (`build/follow.rs`).
        let released = crate::build::follow::released_joints(&self.state, &self.result.joints);
        // The motions that go back to their rest values on release
        // (mitcad#2812), with those values; and whether the drag keeps
        // anything else (a joint's value, a start, a flexible occurrence's
        // own values or placements).
        let mut returned: Vec<(FeatureUid, Motion, f64)> = Vec::new();
        let mut keeps_other = false;
        for joint in self
            .result
            .joints
            .active
            .iter()
            .filter(|j| j.under.is_empty() && !released.contains(&j.uid))
        {
            // Without motions there is nothing to keep: a rigid joint, or
            // the relation that holds a rigid group's levels together
            // (mitcad#4012), which is no joint feature.
            if joint.motions.is_empty() {
                continue;
            }
            let Some(values) = dragged.values.get(&joint.uid) else {
                continue;
            };
            // Those the drag moved off their driven values (by more than a
            // solve's noise) return: no position is kept for them, and one
            // the joint has is taken away below, so that they are at their
            // rest values. One the drag did not move keeps its position.
            let returning: Vec<Motion> = joint
                .motions
                .iter()
                .filter_map(|spec| {
                    let rest = spec.release?;
                    let v = *values.get(&spec.motion)?;
                    let moved_off = spec.target.is_some_and(|t| (v - t).abs() > 1e-6);
                    moved_off.then(|| {
                        returned.push((joint.uid, spec.motion, rest));
                        spec.motion
                    })
                })
                .collect();
            let moved: BTreeMap<Motion, Option<ValueInput>> = joint
                .motions
                .iter()
                .filter(|spec| spec.release.is_none())
                .filter_map(|spec| {
                    let target = spec.target?;
                    // Within its limits, also by a rounding past one where
                    // the drag stopped at it (mitcad#2088).
                    let v = values
                        .get(&spec.motion)?
                        .max(spec.min.unwrap_or(f64::NEG_INFINITY))
                        .min(spec.max.unwrap_or(f64::INFINITY));
                    changed(v, target).then_some((spec.motion, Some(ValueInput::Number(v))))
                })
                .collect();
            // A joint's free motions that moved (mitcad#1745): the joint
            // keeps them as its start values, so that it places its moving
            // side where the drag left it, also when a feature before it
            // places that side.
            let now = self
                .result
                .joints
                .joints
                .get(&joint.uid)
                .and_then(|r| r.values.as_ref());
            let free: BTreeMap<Motion, f64> = joint
                .motions
                .iter()
                .filter(|spec| spec.target.is_none())
                .filter_map(|spec| Some((spec.motion, *values.get(&spec.motion)?)))
                .collect();
            let free_moved = free.iter().any(|(m, v)| {
                let was = joint
                    .motions
                    .iter()
                    .find(|s| s.motion == *m)
                    .and_then(|s| s.start)
                    .or_else(|| now.and_then(|n| n.get(m).copied()));
                was.is_none_or(|was| changed(*v, was))
            });
            let mut def = self.joint_input(joint.uid)?;
            let keeps_start = free_moved && matches!(def, FeatureDef::Joint(_));
            keeps_other |= !moved.is_empty() || keeps_start;
            let drops = {
                let position = match &def {
                    FeatureDef::Joint(j) => &j.position,
                    FeatureDef::AsBuiltJoint(j) => &j.position,
                    _ => unreachable!("a joint"),
                };
                returning.iter().any(|m| position.contains_key(m))
            };
            if moved.is_empty() && !keeps_start && !drops {
                continue;
            }
            let position = match &mut def {
                FeatureDef::Joint(j) => {
                    if keeps_start {
                        j.start.extend(free);
                    }
                    &mut j.position
                }
                FeatureDef::AsBuiltJoint(j) => &mut j.position,
                _ => unreachable!("a joint"),
            };
            for (m, v) in moved {
                position.insert(m, v.expect("a value"));
            }
            for m in &returning {
                position.remove(m);
            }
            edits.push((joint.uid, def));
        }
        // The joints of flexible occurrences that moved (mitcad#1793): their
        // new values become the occurrences' own.
        let mut flex_edits: Vec<(OccurrenceUid, crate::assembly::Flex)> = Vec::new();
        let mut returned_flex: Vec<(OccurrenceUid, FeatureUid, Motion, f64)> = Vec::new();
        for (f, by_joint) in &dragged.flex_values {
            let Some(mut flex) = self
                .state
                .assembly
                .occurrence(*f)
                .and_then(|o| o.flexible.clone())
            else {
                continue;
            };
            let now = self.result.joints.flex_values.get(f);
            let mut any = false;
            for joint in self
                .result
                .joints
                .active
                .iter()
                .filter(|j| j.under.first() == Some(f) && j.row.is_none())
            {
                let Some(values) = by_joint.get(&joint.uid) else {
                    continue;
                };
                for spec in &joint.motions {
                    let Some(v) = values.get(&spec.motion).copied() else {
                        continue;
                    };
                    // One that returns on release (mitcad#2812): back to its
                    // rest value, the occurrence's own position taken away.
                    if let (Some(rest), Some(target)) = (spec.release, spec.target) {
                        if (v - target).abs() > 1e-6 {
                            let mut taken = false;
                            if let Some(own) = flex.position.get_mut(&joint.uid) {
                                taken = own.remove(&spec.motion).is_some();
                                if own.is_empty() {
                                    flex.position.remove(&joint.uid);
                                }
                            }
                            any |= taken;
                            returned_flex.push((*f, joint.uid, spec.motion, rest));
                        }
                        continue;
                    }
                    let kept = match spec.target {
                        Some(target) => changed(v, target).then_some(&mut flex.position),
                        None => {
                            let was = spec.start.or_else(|| {
                                now.and_then(|n| n.get(&joint.uid))
                                    .and_then(|n| n.get(&spec.motion).copied())
                            });
                            was.is_none_or(|was| changed(v, was))
                                .then_some(&mut flex.start)
                        }
                    };
                    if let Some(kept) = kept {
                        kept.entry(joint.uid).or_default().insert(spec.motion, v);
                        any = true;
                        keeps_other = true;
                    }
                }
            }
            if any {
                flex_edits.push((*f, flex));
            }
        }
        // The free parts of flexible occurrences that the drag moved
        // (mitcad#2016): where it left them is kept by the outermost
        // flexible occurrence of their chain, for it alone, as a drag keeps
        // a placed occurrence's own placement.
        for ((chain, part), transform) in &dragged.flexed {
            let Some(path) = self.free_part_moved(chain, *part, transform) else {
                continue;
            };
            keeps_other = true;
            let outer = chain[0];
            let at = match flex_edits.iter().position(|(o, _)| *o == outer) {
                Some(at) => at,
                None => {
                    let Some(flex) = self
                        .state
                        .assembly
                        .occurrence(outer)
                        .and_then(|o| o.flexible.clone())
                    else {
                        continue;
                    };
                    flex_edits.push((outer, flex));
                    flex_edits.len() - 1
                }
            };
            // Where it is before the Move features that move it
            // (mitcad#2025), so that they move it to where the drag left it.
            let rigid = solved_placement(transform).unwrap_or(*transform);
            let base = self.free_part_base(*part, &rigid);
            flex_edits[at].1.keep_placement(path, base);
        }
        let name = self.state.assembly.occurrence_name(occurrence);
        // The values the answer gives for the motions that returned on
        // release (mitcad#2812): their rest values.
        let any_returned = !returned.is_empty() || !returned_flex.is_empty();
        for (uid, motion, rest) in &returned {
            dragged
                .values
                .entry(*uid)
                .or_default()
                .insert(*motion, *rest);
        }
        for (f, uid, motion, rest) in &returned_flex {
            dragged
                .flex_values
                .entry(*f)
                .or_default()
                .entry(*uid)
                .or_default()
                .insert(*motion, *rest);
        }
        // A drag that moved nothing but motions that return on release
        // leaves every occurrence where it was: what it moved is where
        // those motions put it, back at their rest values.
        let back_only = any_returned && !keeps_other;
        if back_only {
            dragged.placements.clear();
            dragged.flexed.clear();
            if edits.is_empty() && flex_edits.is_empty() {
                return Ok(dragged);
            }
        }
        // Kept as rotations and translations to rounding (mitcad#1664,
        // mitcad#1666): rounding that piled up over many drags once made
        // designs that no longer opened, and links that came apart.
        let mut placements = Vec::with_capacity(dragged.placements.len());
        for (o, transform) in &dragged.placements {
            let rigid = solved_placement(transform).ok_or_else(|| {
                invalid(format!(
                    "the joints would place {} by a transform that is not a rotation and a \
                     translation; nothing was moved",
                    self.state.assembly.occurrence_name(*o)
                ))
            })?;
            placements.push((*o, rigid));
        }
        // A part of a linked design moves only inside a flexible occurrence
        // of it, for that occurrence alone (mitcad#2209): its own placement
        // and its joints stay the design's.
        for (o, _) in &placements {
            if let Some(placed) = self.state.assembly.occurrence(*o) {
                self.state.editable(placed.parent)?;
            }
        }
        for (uid, _) in &edits {
            if let Some(entry) = self.state.entry(*uid) {
                self.state.editable(entry.component)?;
            }
        }
        // The joints that hold now (mitcad#1666): the recompute in timeline
        // order must keep them holding where the drag leaves the
        // occurrences, else the drag is refused and nothing moves.
        let held: BTreeSet<FeatureUid> = self
            .result
            .results
            .iter()
            .filter(|r| r.status.is_ok())
            .map(|r| r.uid)
            .collect();
        // An occurrence a feature before the marker places keeps its own
        // placement: the drag is kept only when the joints, with their new
        // start values, put it where the drag left it (mitcad#1745).
        let positioned: Vec<(OccurrenceUid, String)> = placements
            .iter()
            .filter_map(|(o, _)| {
                let by = self.state.positioning_features(*o);
                (!by.is_empty()).then(|| (*o, by.join(", ")))
            })
            .collect();
        // An occurrence whose own placement an earlier feature's linked
        // geometry reads before a joint places it (mitcad#3596: a sketch on
        // another component's face) keeps its own placement too: written,
        // it would move that geometry in its component the other way, and
        // the joint would then place the occurrence elsewhere. The joint's
        // start values put it where the drag left it, which the release
        // check below makes sure of.
        let read_by_links: Vec<OccurrenceUid> = placements
            .iter()
            .map(|(o, _)| *o)
            .filter(|o| !positioned.iter().any(|(p, _)| p == o))
            .filter(|o| own_placement_linked(&self.state, &self.result.joints, *o))
            .collect();
        // Where those are before the drag: with motions that returned on
        // release (mitcad#2812), one may stay there instead.
        let before: BTreeMap<OccurrenceUid, crate::transform::Transform> = if any_returned {
            positioned
                .iter()
                .filter_map(|(o, _)| Some((*o, *self.result.placements.get(o)?)))
                .collect()
        } else {
            BTreeMap::new()
        };
        // A placement written for a component that no joint, assembly
        // constraint or rigid group holds is a free move (mitcad#5279):
        // refused where only moves along joints are kept.
        for (o, _) in &placements {
            if positioned.iter().any(|(p, _)| p == o)
                || read_by_links.contains(o)
                || self.state.assembly.poses.is_joined(*o)
            {
                continue;
            }
            if let Some(parent) = self.state.assembly.occurrence(*o).map(|p| p.parent)
                && let Some(why) = self.movement_refusal(parent, crate::policy::Movement::Free)
            {
                return Err(invalid(format!(
                    "The drag would move a component that no joint holds. {why}"
                )));
            }
        }
        // The occurrences inside flexible occurrences the drag moved, where
        // the preview showed them (mitcad#3473): the release check covers
        // them as it covers the top-level ones.
        let flexed = dragged.flexed.clone();
        self.apply_checked(
            |state| {
                for (o, transform) in &placements {
                    if positioned.iter().any(|(p, _)| p == o) || read_by_links.contains(o) {
                        continue;
                    }
                    state.assembly.occurrence_mut(*o).expect("exists").transform = *transform;
                    // A pose it started from goes (mitcad#3494): the drag
                    // keeps where it left it as its own placement.
                    state.assembly.poses.reset(*o);
                }
                for (uid, def) in &edits {
                    state.edit_feature(*uid, def)?;
                }
                for (o, flex) in &flex_edits {
                    state.assembly.occurrence_mut(*o).expect("exists").flexible =
                        Some(flex.clone());
                }
                Ok((format!("Drag {name}"), ()))
            },
            |state, result| {
                for (o, by) in &positioned {
                    let wanted = placements.iter().find(|(p, _)| p == o).map(|(_, t)| t);
                    let kept = match (wanted, result.placements.get(o)) {
                        (Some(w), Some(at)) => {
                            same_placement(w, at)
                                || before.get(o).is_some_and(|b| same_placement(b, at))
                        }
                        _ => false,
                    };
                    if !kept {
                        return Err(invalid(format!(
                            "{} is placed by {by} in the timeline; capture the position instead",
                            state.assembly.occurrence_name(*o)
                        )));
                    }
                }
                joints_still_hold(state, result, &held, &name)?;
                // Every other occurrence the drag moved is where the
                // preview showed it once recomputed (mitcad#3345), those
                // inside flexible occurrences too (mitcad#3473): else the
                // release would show it elsewhere than the drag left it.
                // Motions that return on release (mitcad#2812) put what
                // they move at their rest values instead.
                if any_returned {
                    return Ok(());
                }
                let unplaced: Vec<&(OccurrenceUid, crate::transform::Transform)> = placements
                    .iter()
                    .filter(|(o, _)| !positioned.iter().any(|(p, _)| p == o))
                    .collect();
                kept_where_dragged(state, result, (&unplaced, &flexed), &name)
            },
        )?;
        dragged.placements = placements;
        Ok(dragged)
    }

    /// The path under which the first flexible occurrence of `chain`
    /// keeps where `part` is (mitcad#2016, [`crate::assembly::Flex`]), when
    /// `part` is a free part of the last one (it has free parts, and no
    /// joint of its component is on the part or on what a rigid group of
    /// the component ties to it) that `transform` puts elsewhere than it is
    /// at the marker; None otherwise. The parts the component's joints
    /// move keep their joints' values instead.
    fn free_part_moved(
        &self,
        chain: &[OccurrenceUid],
        part: OccurrenceUid,
        transform: &crate::transform::Transform,
    ) -> Option<Vec<OccurrenceUid>> {
        let assembly = &self.state.assembly;
        let last = assembly.occurrence(*chain.last()?)?;
        if !last.flexible.as_ref().is_some_and(|f| f.free_parts) {
            return None;
        }
        let joints = &self.result.joints;
        // With the rigid groups of components above on parts of the chain
        // (mitcad#4009).
        let members = crate::joints::group_within(joints, chain, last.component, part);
        if crate::joints::joined_in(joints, last.component, &members) {
            return None;
        }
        let mut path = chain[1..].to_vec();
        path.push(part);
        if !assembly.flex_path_holds(chain[0], &path) {
            return None;
        }
        let now = crate::joints::flexed_step(&joints.flexed, chain, part)
            .or_else(|| self.placement(part))?;
        (!same_placement(&now, transform)).then_some(path)
    }
}

/// Whether two placements agree as a solve repeats them (1e-3 mm, 1e-6 in
/// the rotation's entries): a drag the timeline does not keep is off by far
/// more.
pub(super) fn same_placement(
    a: &crate::transform::Transform,
    b: &crate::transform::Transform,
) -> bool {
    let rotation = (0..3).all(|r| (0..3).all(|c| (a.linear[r][c] - b.linear[r][c]).abs() <= 1e-6));
    let translation = (0..3).all(|i| (a.translation[i] - b.translation[i]).abs() <= 1e-3);
    rotation && translation
}

/// Whether a feature before the first joint that places `occurrence`
/// reads its own placement through linked geometry (mitcad#3596): a
/// sketch on a face of another component, a linked projection or another
/// link (`policy::feature_links`) whose source or target path goes through
/// it, past the part both paths share (that part cancels out of the link's
/// transform, `links.rs`). Only when that first joint is a Joint, which
/// keeps a drag's free motions as its start values and so places the
/// occurrence without its own placement: an as-built joint or a
/// constraint set takes where the occurrence is from that placement.
fn own_placement_linked(
    state: &super::DocState,
    joints: &crate::joints::JointsState,
    occurrence: OccurrenceUid,
) -> bool {
    use crate::links::OccurrenceLinkExt;
    let index = |uid: FeatureUid| state.features.iter().position(|f| f.uid == uid);
    let Some(first) = joints
        .active
        .iter()
        .filter(|j| j.under.is_empty() && j.a.iter().chain(&j.b).any(|o| *o == occurrence))
        .filter_map(|j| index(j.uid))
        .min()
    else {
        return false;
    };
    if !matches!(state.features[first].def, FeatureDef::Joint(_)) {
        return false;
    }
    state.features[..first]
        .iter()
        .filter(|f| !f.suppressed)
        .any(|f| {
            crate::policy::feature_links(&f.def)
                .into_iter()
                .any(|link| {
                    let Ok(target) = link.target_path(&state.assembly, f.component) else {
                        return false;
                    };
                    let source = &link.source.0;
                    let shared = source
                        .iter()
                        .zip(&target)
                        .take_while(|(s, t)| s == t)
                        .count();
                    source[shared..].contains(&occurrence) || target[shared..].contains(&occurrence)
                })
        })
}

/// Refuses a drag after which a joint, as-built joint, rigid group,
/// constraint set or motion link that held before fails when the design
/// is recomputed in timeline order (mitcad#1666), naming them and why the
/// first fails.
fn joints_still_hold<S>(
    state: &super::DocState,
    result: &crate::recompute::Recomputed<S>,
    held: &BTreeSet<FeatureUid>,
    dragged: &str,
) -> Result<(), ModelError> {
    let mut failed = Vec::new();
    for r in &result.results {
        let Some(error) = r.status.failure() else {
            continue;
        };
        let Some(entry) = state.entry(r.uid) else {
            continue;
        };
        if held.contains(&r.uid) && crate::joints::applies(&entry.def) {
            failed.push((entry.name.clone(), error.message.clone()));
        }
    }
    let Some((first, why)) = failed.first() else {
        return Ok(());
    };
    let names: Vec<&str> = failed.iter().map(|(n, _)| n.as_str()).collect();
    let list = match names.as_slice() {
        [one] => (*one).to_owned(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
        [] => unreachable!("one at least"),
    };
    Err(invalid(format!(
        "{dragged} was not moved: where the drag would leave it, {list} would no longer hold \
         ({first}: {why})"
    )))
}

/// Why a drag of `occurrence` cannot start where the occurrences are
/// shown (mitcad#3345, [`crate::joints::drag_start_conflict`]): the joints
/// and constraint rows that do not hold there, by name.
fn drag_start_refusal(
    state: &super::DocState,
    occurrence: OccurrenceUid,
    conflict: &[(FeatureUid, Option<usize>)],
) -> String {
    let name = state.assembly.occurrence_name(occurrence);
    let names: Vec<String> = conflict
        .iter()
        .map(|(uid, row)| crate::joints::relation_name(state, *uid, *row))
        .collect();
    match names.as_slice() {
        [one] => format!(
            "{name} cannot be dragged: {one} does not hold where the components are, so the \
             drag would make them jump; edit or suppress what conflicts with it"
        ),
        _ => format!(
            "{name} cannot be dragged: {} do not hold together where the components are, so \
             the drag would make them jump; edit or suppress one of them",
            crate::joints::listed(&names)
        ),
    }
}

/// Refuses a drag after which an occurrence it moved is elsewhere once the
/// design is recomputed in timeline order (mitcad#3345): each top-level
/// one of `moved` with where the drag left it, and each one inside
/// flexible occurrences of `flexed` with where the drag left it for that
/// chain of them (mitcad#3473). Names the joints and constraint rows on
/// the moved occurrences that the recompute's frames do not let hold where
/// the drag leaves them, or that do not hold in the recompute.
fn kept_where_dragged<S>(
    state: &super::DocState,
    result: &crate::recompute::Recomputed<S>,
    (moved, flexed): (
        &[&(OccurrenceUid, crate::transform::Transform)],
        &[crate::joints::FlexedChange],
    ),
    dragged: &str,
) -> Result<(), ModelError> {
    let assembly = &state.assembly;
    let own = |o: OccurrenceUid| assembly.occurrence(o).map(|p| p.transform);
    let top = moved.iter().find_map(|(o, wanted)| {
        let at = result.placements.get(o).copied().or_else(|| own(*o));
        (!at.is_some_and(|at| crate::joints::same_pose(wanted, &at)))
            .then(|| assembly.occurrence_name(*o))
    });
    let inner = || {
        flexed.iter().find_map(|((chain, part), wanted)| {
            let at = crate::joints::flexed_step(&result.joints.flexed, chain, *part)
                .or_else(|| result.placements.get(part).copied())
                .or_else(|| own(*part));
            (!at.is_some_and(|at| crate::joints::same_pose(wanted, &at))).then(|| {
                let mut path = chain.clone();
                path.push(*part);
                assembly.path_name(&path)
            })
        })
    };
    let Some(other) = top.or_else(inner) else {
        return Ok(());
    };
    // Where the drag leaves the occurrences, with the recompute's frames.
    let mut shown = result.placements.clone();
    shown.extend(moved.iter().map(|m| **m));
    let mut shown_flexed = result.joints.flexed.clone();
    shown_flexed.extend(flexed.iter().cloned());
    // Those on the occurrences the drag moved that do not hold there, then
    // those that do not hold in the recompute.
    let mut loose: Vec<String> = Vec::new();
    for (placements, flexed_at) in [
        (&shown, &shown_flexed),
        (&result.placements, &result.joints.flexed),
    ] {
        for joint in &result.joints.active {
            let on_moved = joint.a.iter().chain(&joint.b).any(|p| {
                moved.iter().any(|(m, _)| m == p) || flexed.iter().any(|((_, f), _)| f == p)
            });
            if !on_moved || crate::joints::relation_holds(joint, placements, flexed_at) {
                continue;
            }
            let name = crate::joints::relation_name(state, joint.uid, joint.row);
            if !loose.contains(&name) {
                loose.push(name);
            }
        }
    }
    Err(invalid(match loose.as_slice() {
        [] => format!(
            "{dragged} was not moved: recomputed in timeline order, the joints would not keep \
             {other} where the drag leaves it"
        ),
        [one] => format!(
            "{dragged} was not moved: recomputed in timeline order, {one} would not hold, and \
             {other} would not stay where the drag leaves it"
        ),
        _ => format!(
            "{dragged} was not moved: recomputed in timeline order, {} would not hold together, \
             and {other} would not stay where the drag leaves it",
            crate::joints::listed(&loose)
        ),
    }))
}

// Joint origins and constraint rows before they are added (mitcad#778: the
// api's `joint_frame` and `constraint_row` queries answer with these, and
// the import calls them without the api).

impl<K: Kernel> Document<K> {
    /// An occurrence path from `component`: uids (`O1/O4`), names
    /// (`Arm:1/Pin:2`), or empty for the component's own geometry.
    pub fn occurrence_path_from(
        &self,
        component: ComponentUid,
        text: &str,
    ) -> Result<Vec<OccurrenceUid>, String> {
        let a = self.assembly();
        crate::joints::find_path_from(a, component, text)
            .ok_or_else(|| format!("no occurrence {text} in {}", a.name(component)))
    }

    /// The frame a joint origin gives at the marker, as a joint would
    /// resolve it: `geometry` on the occurrence path `occurrence` from
    /// `from` ([`Document::occurrence_path_from`]), with `frame_override`,
    /// placed by the path's occurrences into the coordinates of `from`.
    /// The geometry must be the component's the path ends in.
    pub fn joint_frame(
        &self,
        from: ComponentUid,
        occurrence: &str,
        geometry: &GeomRef,
        frame_override: Option<&FrameOverride>,
    ) -> Result<OriginFrame, String> {
        self.joint_frame_directed(from, occurrence, geometry, None, frame_override)
    }

    /// [`Document::joint_frame`] of an origin on a point with its
    /// `direction` (mitcad#3185): the frame aimed along it, as the joint
    /// resolves it. The direction must be geometry of the same component.
    pub fn joint_frame_directed(
        &self,
        from: ComponentUid,
        occurrence: &str,
        geometry: &GeomRef,
        direction: Option<&OriginDirection>,
        frame_override: Option<&FrameOverride>,
    ) -> Result<OriginFrame, String> {
        let a = self.assembly();
        let path = self.occurrence_path_from(from, occurrence)?;
        let at = path_component(a, from, &path)?;
        self.geometry_in(at, geometry)?;
        if let Some(d) = direction {
            self.geometry_in(at, &d.geometry)?;
        }
        let origin = JointOrigin {
            occurrence: OccurrencePath(path.clone()),
            geometry: geometry.clone(),
            direction: direction.cloned(),
            frame_override: frame_override.copied(),
        };
        let local = joint_origin_frame(&mut self.resolver(), &origin)?;
        Ok(OriginFrame {
            component: at,
            frame: self.path_transform(&path).after(&local),
            local,
        })
    }

    /// Fails unless `geometry` is the component `at`'s (or fixed
    /// geometry, which is any component's).
    fn geometry_in(&self, at: ComponentUid, geometry: &GeomRef) -> Result<(), String> {
        let a = self.assembly();
        let owner = match geometry {
            GeomRef::Face { body, .. }
            | GeomRef::Edge { body, .. }
            | GeomRef::Vertex { body, .. }
            | GeomRef::Body(body) => Some(
                self.body_component(*body)
                    .ok_or_else(|| format!("body {body} does not exist at the marker"))?,
            ),
            GeomRef::Datum(uid)
            | GeomRef::SketchCurves { sketch: uid, .. }
            | GeomRef::SketchPoint { sketch: uid, .. }
            | GeomRef::Mount { feature: uid, .. } => Some(
                self.feature(*uid)
                    .ok_or_else(|| format!("feature {uid} does not exist"))?
                    .component,
            ),
            _ => None,
        };
        if let Some(owner) = owner
            && owner != at
        {
            return Err(format!(
                "{} is in {}, not in {}",
                geometry,
                a.name(owner),
                a.name(at)
            ));
        }
        Ok(())
    }

    /// A reference of a constraint row at the marker, its frame placed by
    /// its path into `component`'s coordinates.
    fn row_geo(
        &self,
        component: ComponentUid,
        reference: &RowReference<'_>,
    ) -> Result<Geo, String> {
        let path = self.occurrence_path_from(component, reference.occurrence)?;
        let origin = JointOrigin {
            occurrence: OccurrencePath(path.clone()),
            geometry: reference.geometry.clone(),
            direction: None,
            frame_override: reference.frame_override,
        };
        let mut geo = resolve_geo(&mut self.resolver(), &origin)?;
        geo.frame = self.path_transform(&path).after(&geo.frame);
        Ok(geo)
    }

    /// A constraint row's references before the row is added, in
    /// `component` (paths from it): their kinds, the types they fit (the
    /// likeliest first), what they measure where they are (an align's
    /// `offset`, the `angle` between their z axes, an insert's `twist`: the
    /// turn a locked insert records), and for a type (a center held
    /// parallel or not, mitcad#3495) whether they fit it, else why not and
    /// which reference. A reference that does not resolve fails with its key
    /// (`a: …`).
    pub fn constraint_row(
        &self,
        component: ComponentUid,
        a: &RowReference<'_>,
        b: &RowReference<'_>,
        a2: Option<&RowReference<'_>>,
        b2: Option<&RowReference<'_>>,
        check: Option<RowTypeCheck>,
    ) -> Result<RowCheck, String> {
        let geo = |key: &str, reference: &RowReference<'_>| {
            self.row_geo(component, reference)
                .map_err(|e| format!("{key}: {e}"))
        };
        let a = geo("a", a)?;
        let b = geo("b", b)?;
        let a2 = a2.map(|r| geo("a2", r)).transpose()?;
        let b2 = b2.map(|r| geo("b2", r)).transpose()?;
        Ok(RowCheck {
            types: fitting_types(&a, &b),
            measures: measures(&a, &b),
            fits: check
                .map(|c| constraint_fits(c.kind, &a, a2.as_ref(), &b, b2.as_ref(), c.parallel)),
            a,
            b,
        })
    }
}

// Offsets measured from faces (mitcad#5789): where a drag of an offset's
// arrow snaps.

/// A value a drag of a joint's offset snaps to ([`Document::offset_snaps`]):
/// the plain offset at which face `a` of side A lies flush with face `b`
/// of side B.
#[derive(Debug, Clone, PartialEq)]
pub struct OffsetSnap {
    pub value: f64,
    pub a: GeomRef,
    pub b: GeomRef,
}

/// The snaps of one offset of a joint being made or edited, and how its
/// reference shifts its value.
#[derive(Debug, Clone, PartialEq)]
pub struct OffsetSnaps {
    pub snaps: Vec<OffsetSnap>,
    /// The plain offset less the field's value under the reference `from`
    /// ([`crate::joints::plain_offset`] at 0); 0 without one.
    pub shift: f64,
}

impl<K: Kernel> Document<K> {
    /// The planar faces of the bodies of the component the side `origin`'s
    /// path ends in (from `component`), each with a point on it and its
    /// outward normal in that component's coordinates.
    fn side_faces(
        &self,
        component: ComponentUid,
        origin: &JointOrigin,
    ) -> Result<Vec<(GeomRef, Vec3, Vec3)>, String> {
        let at = path_component(self.assembly(), component, &origin.occurrence.0)?;
        let mut faces = Vec::new();
        for body in self.bodies() {
            if self.body_component(body.uid) != Some(at) {
                continue;
            }
            let Ok(listed) = self.kernel().faces(body.shape) else {
                continue;
            };
            for info in listed {
                let Some(face) = info.names.first().and_then(|n| n.parse().ok()) else {
                    continue;
                };
                let geometry = GeomRef::Face {
                    body: body.uid,
                    face,
                };
                let on = JointOrigin {
                    occurrence: origin.occurrence.clone(),
                    geometry: geometry.clone(),
                    direction: None,
                    frame_override: None,
                };
                let Ok(geo) = resolve_geo(&mut self.resolver(), &on) else {
                    continue;
                };
                if geo.kind == crate::constraints::GeoKind::Plane {
                    let [point, _, _, normal] = crate::joints::frame_parts(&geo.frame);
                    faces.push((geometry, point, normal));
                }
            }
        }
        Ok(faces)
    }

    /// Where a joint between two origins stands when they are an outside and
    /// an inside threaded end (mitcad#6756), at `gap` or their default,
    /// without a Z Offset, or a threaded end and an ordinary body whose
    /// origin says that it stands there (mitcad#6920); None for any others.
    pub fn thread_seat(
        &self,
        a: &JointOrigin,
        b: &JointOrigin,
        flip: bool,
        gap: Option<f64>,
    ) -> Option<crate::thread_seat::ThreadSeat> {
        let ((a, local_a), (b, local_b)) = match (self.threaded_end(a), self.threaded_end(b)) {
            (Some(a), Some(b)) => (a, b),
            (Some(a), None) => {
                let b = self.body_end_kept(b, &a.0.thread)?;
                (a, b)
            }
            (None, Some(b)) => (self.body_end_kept(a, &b.0.thread)?, b),
            (None, None) => return None,
        };
        crate::thread_seat::seat((&a, &local_a), (&b, &local_b), flip, gap, 0.0)
    }

    /// Where a drag of a joint's offset along its axis `axis` (0 x, 1 y,
    /// 2 z) snaps (mitcad#5789): the plain offsets at which a planar face
    /// of the component of side `a` square to that axis lies flush with a
    /// parallel planar face of the component of side `b`, computed in
    /// closed form with the joint's free motions at 0 (not from where the
    /// bodies are shown), sorted, each value once. `from` is the offset's
    /// reference now, whose shift the answer gives; without one, along z,
    /// the shift is that of the sides' threaded ends at the joint's `gap`
    /// (mitcad#6756). Paths are from `component`.
    #[allow(clippy::too_many_arguments)]
    pub fn offset_snaps(
        &self,
        component: ComponentUid,
        a: &JointOrigin,
        b: &JointOrigin,
        angle: f64,
        flip: bool,
        axis: usize,
        from: Option<&crate::features::OffsetReference>,
        gap: Option<f64>,
    ) -> Result<OffsetSnaps, String> {
        if axis > 2 {
            return Err("the offset's axis is x, y or z".to_owned());
        }
        let local_a = joint_origin_frame(&mut self.resolver(), a).map_err(|e| format!("a: {e}"))?;
        let local_b = joint_origin_frame(&mut self.resolver(), b).map_err(|e| format!("b: {e}"))?;
        let faces_a = self.side_faces(component, a)?;
        let faces_b = self.side_faces(component, b)?;
        let listed = |faces: &[(GeomRef, Vec3, Vec3)]| -> Vec<(usize, Vec3, Vec3)> {
            faces
                .iter()
                .enumerate()
                .map(|(i, (_, p, n))| (i, *p, *n))
                .collect()
        };
        let snaps = crate::joints::flush_offsets(
            axis,
            &listed(&faces_a),
            &local_a,
            &listed(&faces_b),
            &local_b,
            angle,
            flip,
        )
        .into_iter()
        .map(|(value, ia, ib)| OffsetSnap {
            value,
            a: faces_a[ia].0.clone(),
            b: faces_b[ib].0.clone(),
        })
        .collect();
        let shift = match from {
            // Threaded ends (mitcad#6756) give the depth the offset goes
            // on from.
            None if axis == 2 => self.thread_seat(a, b, flip, gap).map_or(0.0, |s| s.shift),
            None => 0.0,
            Some(r) => {
                let geo = |origin: &JointOrigin| -> Result<crate::joints::OffsetGeo, String> {
                    let resolved = resolve_geo(&mut self.resolver(), origin)?;
                    crate::joints::OffsetGeo::of(
                        &origin.geometry,
                        &resolved,
                        &self.assembly().path_name(&origin.occurrence.0),
                    )
                };
                crate::joints::plain_offset(
                    0.0,
                    axis,
                    &geo(&r.a)?,
                    &local_a,
                    &geo(&r.b)?,
                    &local_b,
                    angle,
                    flip,
                )
                .map_err(|_| "the offset's reference is not square to its axis".to_owned())?
            }
        };
        Ok(OffsetSnaps { snaps, shift })
    }
}
