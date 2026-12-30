// SPDX-License-Identifier: MIT
//! Pocket Insert: seat an occurrence with a rigid joint and cut its target
//! body with the seated part and the part's sideways insertion sweep.

use serde::{Deserialize, Serialize};

use super::combine::{grown_tools, united_tools};
use super::extrude_scope::{BodyTarget, ComponentTarget, CutScope, TargetScope};
use super::geom_ref::{GeomRef, Want, placed_at};
use super::mapping::map_params;
use super::pattern::none;
use super::point_pattern::{axis_in, placement, plane_in};
use super::reference::insertion_slot_to_plane;
use super::seat::Seat;
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput, OccurrencePath,
    References, is_false,
};
use crate::assembly::inverse;
use crate::datum::{DatumAxis, DatumPlane};
use crate::ids::{BodyUid, OccurrenceUid};
use crate::kernel::{Kernel, Plane};
use crate::links::OccurrenceLink;
use crate::notice::NoticePlace;
use crate::parameters::ParamId;
use crate::profile::SketchFrame;
use crate::transform::Transform;
use mitcad_vec3::{add, dot, scale, sub, unit};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SweepFrom {
    #[default]
    Axis,
    Back,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PocketInsertDef<P = ParamId> {
    pub context: ComponentTarget,
    pub target: BodyTarget,
    pub target_axis: GeomRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_face: Option<GeomRef>,
    pub exit_face: GeomRef,
    pub part_occurrence: OccurrencePath,
    pub part_face: GeomRef,
    pub part_axis: GeomRef,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub offset: Option<P>,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub angle: Option<P>,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub clearance: Option<P>,
    #[serde(default)]
    pub sweep_from: SweepFrom,
    /// Keep Appearances (mitcad#5763): the pocket's faces keep the seated
    /// part's looks, as Combine's tools' faces do (mitcad#5759): those of
    /// the part's faces by their names, the insertion slot's walls the
    /// part's bodies' look where they all have the same. Left out or
    /// false: the pocket shows the target's look alone.
    #[serde(default, skip_serializing_if = "is_false")]
    pub keep_appearances: bool,
}

impl<P> PocketInsertDef<P> {
    pub const TYPE: &'static str = "pocket_insert";
    pub const BASE_NAME: &'static str = "Pocket Insert";

    map_params! {
        PocketInsertDef {
            context: clone,
            target: clone,
            target_axis: clone,
            target_face: clone,
            exit_face: clone,
            part_occurrence: clone,
            part_face: clone,
            part_axis: clone,
            offset: option,
            angle: option,
            clearance: option,
            sweep_from: copy,
            keep_appearances: copy,
        }
    }

    pub(crate) fn paths(&self) -> [&OccurrencePath; 3] {
        [
            &self.context.occurrence,
            &self.target.occurrence,
            &self.part_occurrence,
        ]
    }

    pub(crate) fn paths_mut(&mut self) -> [&mut OccurrencePath; 3] {
        [
            &mut self.context.occurrence,
            &mut self.target.occurrence,
            &mut self.part_occurrence,
        ]
    }

    pub(crate) fn joint_paths(&self) -> Result<(&[OccurrenceUid], &[OccurrenceUid]), String> {
        let context = self.context.occurrence.0.as_slice();
        let part = self
            .part_occurrence
            .0
            .strip_prefix(context)
            .filter(|path| !path.is_empty())
            .ok_or("the part must be placed inside the insertion's assembly")?;
        let target = self
            .target
            .occurrence
            .0
            .strip_prefix(context)
            .ok_or("the target must be inside the insertion's assembly")?;
        if part
            .first()
            .is_some_and(|first| target.first() == Some(first))
        {
            return Err("the part and target must move independently in this assembly".to_owned());
        }
        Ok((part, target))
    }

    fn link(&self, source: &OccurrencePath) -> OccurrenceLink {
        OccurrenceLink {
            source: source.clone(),
            target: self.context.occurrence.clone(),
            position: None,
        }
    }

    pub(crate) fn scope(&self) -> CutScope {
        CutScope {
            context: self.context.clone(),
            targets: TargetScope::Explicit {
                included: vec![ComponentTarget {
                    component: self.target.component,
                    occurrence: self.target.occurrence.clone(),
                }],
                excluded_bodies: Vec::new(),
                bodies: vec![self.target.clone()],
            },
            initialize_on_cut: false,
            frames: Vec::new(),
            follows: false,
        }
    }
}

impl FeatureInfo for PocketInsertDef {
    fn references(&self) -> References {
        let mut refs = References::default();
        refs.body(self.target.body);
        for geometry in [
            &self.target_axis,
            &self.exit_face,
            &self.part_face,
            &self.part_axis,
        ]
        .into_iter()
        .chain(self.target_face.iter())
        {
            geometry.add_to(&mut refs);
        }
        refs
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        self.joint_paths()?;
        self.scope().check()?;
        ctx.body(self.target.body)?;
        if !matches!(&self.exit_face, GeomRef::Face { body, .. } if *body == self.target.body) {
            return Err("pick the exit face on the target body".to_owned());
        }
        self.exit_face.check(ctx, Want::Plane)?;
        if !matches!(&self.part_face, GeomRef::Face { .. }) {
            return Err("pick a seating face on the part".to_owned());
        }
        self.part_face.check(ctx, Want::Plane)?;
        self.part_axis.check(ctx, Want::Axis)?;
        if let Some(face) = &self.target_face {
            if !matches!(face, GeomRef::Face { .. }) {
                return Err("pick the face to measure the offset from".to_owned());
            }
            face.check(ctx, Want::Plane)?;
        } else if !matches!(&self.target_axis, GeomRef::Edge { body, .. } if *body == self.target.body)
        {
            return Err("pick a hole rim or give an axis and its offset face".to_owned());
        }
        self.target_axis.check(ctx, Want::Axis)
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        validate_values(
            self.offset.map(value),
            self.angle.map(value),
            self.clearance.map(value),
        )
    }

    fn creates_bodies(&self) -> bool {
        true
    }

    fn changed_bodies(&self) -> ChangedBodies {
        // The target, or the pieces of its own that the picked occurrence gets
        // when other occurrences share it.
        ChangedBodies::anywhere()
    }

    fn stored(&self) -> bool {
        // Not stored: applied to the whole assembly.
        false
    }
}

fn validate_values(
    offset: Option<f64>,
    angle: Option<f64>,
    clearance: Option<f64>,
) -> Result<(), String> {
    if offset.is_some_and(|value| !value.is_finite())
        || angle.is_some_and(|value| !value.is_finite())
    {
        return Err("the seating offset and angle must be finite".to_owned());
    }
    if clearance.is_some_and(|value| !value.is_finite() || value < 0.0) {
        return Err(super::combine::CLEARANCE_NEGATIVE.to_owned());
    }
    Ok(())
}

/// A rigid joint prepared on the same input geometry as the cut. Each
/// frame is local to the component its own picked occurrence places.
#[derive(Debug, Clone, Copy)]
pub struct PocketJointFrames {
    pub(crate) part: Transform,
    pub(crate) target: Transform,
    pub(crate) alignment: Transform,
    pub(crate) preview: Transform,
}

fn frame_transform(frame: &SketchFrame) -> Transform {
    let z = frame.normal();
    Transform {
        linear: std::array::from_fn(|r| [frame.x_axis[r], frame.y_axis[r], z[r]]),
        translation: frame.origin,
    }
}

fn face_issue(reference: &GeomRef, message: &str, detail: String) -> String {
    match reference {
        GeomRef::Face { body, face } => {
            placed_at(NoticePlace::face(face.to_string()), *body, message, detail)
        }
        _ => message.to_owned(),
    }
}

/// Intersect the picked axis with the face it is measured from, pointing
/// into the material as the orientation of that face says.
fn at_face(axis: DatumAxis, plane: DatumPlane, reference: &GeomRef) -> Result<SketchFrame, String> {
    let Some(axis_dir) = unit(axis.direction) else {
        return Err("the seating axis has no direction".to_owned());
    };
    let normal = plane.normal();
    let along = dot(axis_dir, normal);
    if along.abs() <= 1.0e-8 {
        let message = "the seating axis must cross the selected face";
        return Err(face_issue(reference, message, message.to_owned()));
    }
    let distance = dot(sub(plane.origin, axis.origin), normal) / along;
    let origin = add(axis.origin, scale(axis_dir, distance));
    let inward = scale(axis_dir, -along.signum());
    Ok(DatumPlane::from_normal(origin, inward, Some(plane.x_axis)).frame())
}

impl<K: Kernel> Evaluate<K> for PocketInsertDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let values = self.map_params(&mut |_, param| ctx.param(*param))?;
        validate_values(values.offset, values.angle, values.clearance)?;
        if self.context.component != ctx.component() {
            return Err("the insertion context must be the feature's assembly".to_owned());
        }
        self.joint_paths()?;
        let (target_component, target_at) = ctx.linked(&self.link(&self.target.occurrence))?;
        if target_component != self.target.component {
            return Err("the target occurrence no longer holds the selected body".to_owned());
        }
        let (part_component, _) = ctx.linked(&self.link(&self.part_occurrence))?;
        let from_part_world = inverse(&placement(ctx, &self.part_occurrence)?);
        let part_axis = axis_in(
            ctx,
            &self.part_axis,
            &self.part_occurrence,
            &from_part_world,
        )?;
        let part_plane = plane_in(
            ctx,
            &self.part_face,
            &self.part_occurrence,
            &from_part_world,
        )?;
        let part_frame = at_face(part_axis, part_plane, &self.part_face)?;

        let from_target_world = inverse(&placement(ctx, &self.target.occurrence)?);
        let target_frame = if let Some(face) = &self.target_face {
            let axis = axis_in(
                ctx,
                &self.target_axis,
                &self.target.occurrence,
                &from_target_world,
            )?;
            let plane = plane_in(ctx, face, &self.target.occurrence, &from_target_world)?;
            at_face(axis, plane, face)?
        } else {
            let seat = ctx.seat(&Seat {
                shaft: self.target_axis.clone(),
                link: Some(self.link(&self.target.occurrence)),
                offset: None,
                flip: false,
                near: None,
            })?;
            if !seat.hole {
                return Err("pick the circular rim of a hole in the target".to_owned());
            }
            inverse(&target_at).apply_frame(&seat.sketch_frame())
        };
        let offset = values.offset.unwrap_or(0.0);
        let alignment = crate::joints::alignment(values.angle.unwrap_or(0.0), offset, false);
        let target_frame = frame_transform(&target_frame);
        let context_world = placement(ctx, &self.context.occurrence)?;
        let joint = PocketJointFrames {
            part: frame_transform(&part_frame),
            target: target_frame,
            alignment,
            preview: context_world
                .after(&target_at)
                .after(&target_frame)
                .after(&crate::joints::alignment(0.0, offset, false)),
        };
        let seat = target_at.after(&joint.target).after(&alignment);
        let placed_part = seat.after(&inverse(&joint.part));
        let clearance = values.clearance.unwrap_or(0.0);
        let placed = ctx
            .bodies_in(part_component)
            .into_iter()
            .filter(|(_, shape)| {
                !ctx.is_mesh(shape) && !matches!(ctx.kernel.solid_count(shape), Ok(0))
            })
            .map(|(uid, shape)| {
                ctx.kernel
                    .transform_shape(&shape, &placed_part, None)
                    .map(|shape| (uid, shape))
                    .map_err(|error| error.to_string())
            })
            .collect::<Result<Vec<_>, _>>()?;
        // The part's bodies, for Keep Appearances (mitcad#5763).
        let part_bodies: Vec<BodyUid> = placed.iter().map(|(uid, _)| *uid).collect();
        let tools: Vec<K::Shape> = placed.into_iter().map(|(_, shape)| shape).collect();
        if tools.is_empty() {
            return Err("the part has no solid body to make a pocket".to_owned());
        }
        let tools = if clearance > 0.0 {
            grown_tools(ctx, &tools, clearance)?
        } else {
            tools
        };
        let pocket = united_tools(ctx.kernel, &tools)?;

        let exit = plane_in(
            ctx,
            &self.exit_face,
            &self.target.occurrence,
            &from_target_world,
        )?;
        let exit_frame = target_at.apply_frame(&exit.frame());
        let outward = exit_frame.normal();
        let axis = seat.apply_vector([0.0, 0.0, 1.0]);
        let reach = insertion_slot_to_plane(
            seat.translation,
            axis,
            Plane {
                origin: exit_frame.origin,
                normal: outward,
            },
        )
        .map_err(|error| face_issue(&self.exit_face, &error, error.clone()))?;
        // The helper measures the sideways reach; its component along the
        // face normal is the distance of the outward sweep to this plane.
        let travel = reach.distance * dot(reach.direction, outward);
        if !travel.is_finite() || travel <= 1.0e-6 {
            let message = "the exit face must open away from the seated part";
            return Err(face_issue(&self.exit_face, message, message.to_owned()));
        }
        let (slot, covers) = ctx
            .kernel
            .insertion_prism(
                ctx.uid,
                &pocket,
                seat.translation,
                outward,
                travel,
                self.sweep_from == SweepFrom::Back,
            )
            .map_err(|error| {
                face_issue(
                    &self.exit_face,
                    "the insertion slot could not be swept to the exit face",
                    error.to_string(),
                )
            })?;
        if self.sweep_from == SweepFrom::Axis && !covers {
            let places = [&self.part_face, &self.exit_face]
                .into_iter()
                .filter_map(|reference| match reference {
                    GeomRef::Face { body, face } => {
                        Some(NoticePlace::face(face.to_string()).in_body(&body.to_string()))
                    }
                    _ => None,
                })
                .collect();
            ctx.remark("sweeping from the axis leaves material in the way; choose Back for the full clearance", places);
        }
        let tool = united_tools(ctx.kernel, &[pocket, slot])?;
        let scope = self.scope();
        let discovery = scope.discover(ctx)?;
        // The bodies the cut may change, as they are before it: their faces
        // are no part's (Keep Appearances, mitcad#5763).
        let targets = if self.keep_appearances {
            discovery.target_shapes()
        } else {
            Vec::new()
        };
        let mut output = scope.apply(ctx, discovery, tool)?;
        output.extras.pocket_joint = Some(joint);
        if self.keep_appearances {
            let sources: Vec<(BodyUid, &K::Shape)> =
                part_bodies.iter().copied().zip(tools.iter()).collect();
            let own: Vec<&K::Shape> = targets.iter().collect();
            let results = super::kept_faces::set_shapes(&output.changes);
            let mut kept = super::kept_faces::kept_faces(ctx.kernel, &results, &sources, &own);
            // The slot is swept from the part's bodies together: its faces
            // take their look where they agree.
            let from: Vec<super::FaceSource> = part_bodies
                .iter()
                .map(|body| super::FaceSource {
                    body: *body,
                    names: Vec::new(),
                })
                .collect();
            super::kept_faces::add_kept(
                &mut kept,
                super::kept_faces::made_from(
                    ctx.kernel,
                    ctx.uid,
                    &["slot_wall", "slot_start", "slot_exit"],
                    &results,
                    &from,
                ),
            );
            output.kept_faces = kept;
        }
        Ok(output)
    }
}
