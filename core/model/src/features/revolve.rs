// SPDX-License-Identifier: MIT
//! Revolve: profiles of a sketch (or a planar face of a body, mitcad#539)
//! turned about an axis into a tool body, with the operations of an
//! extrusion.

use std::borrow::Cow;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::areas::{self, AreaDef, Pick};
use super::curve_loop::{self, ProfileCurves};
use super::effects::names_participants;
use super::extrude::{
    EdgeProfile, Operation, ProfileRef, REVOLVE_SURFACE_ONLY, apply_operation, check_participants,
    is_zero, participant_bodies, profile_references, profile_regions, refuse_curved,
};
use super::geom_ref::AxisRef;
use super::path;
use super::reference::{ExtentObject, project_axis};
use super::sheet_curves::SheetCurves;
use super::surface_sweeps;
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput, References,
    ToolUse, is_false,
};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{Axis, FaceRevolveSpec, Kernel, RevolveSpec, Target};
use crate::links::OccurrenceLink;
use crate::parameters::ParamId;
use crate::profile::{ProfileRegion, SketchFrame};
use crate::transform::Transform;

const FULL_TURN: f64 = std::f64::consts::TAU;

/// How far the revolution turns; angles in radians, positive by the right
/// hand rule about the axis direction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum RevolveExtent<P = ParamId> {
    /// One side; a negative angle turns the other way, 2 pi is a full turn.
    Angle { angle: P },
    /// A full turn.
    Full,
    /// `angle` to each side (a symmetric revolve measures per side).
    Symmetric { angle: P },
    /// `angle1` the positive way, `angle2` the other; a negative `angle2`
    /// ends side two past the profile (mitcad#955): the turn runs from
    /// `-angle2` to `angle1`, the profile turned there first.
    TwoSides { angle1: P, angle2: P },
    /// The positive way up to an object: its first face reached, or
    /// through a body (`through`, mitcad#539) to its last face, where the
    /// turn leaves it.
    ToObject { object: Box<ExtentObject> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevolveDef<P = ParamId> {
    /// Regions of one sketch, a set (see `extrude::selected_regions`); none
    /// for a surface revolution of curves only.
    #[serde(
        default,
        deserialize_with = "super::extrude::profile_set",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub profiles: Vec<ProfileRef>,
    /// A sketch line, an origin or construction axis, a straight edge, a
    /// fixed axis, or a straight free edge of a surface body (mitcad#2889).
    pub axis: AxisRef,
    /// Projects the axis into the sketch plane (`isProjectAxis` in .f3d designs).
    #[serde(default, skip_serializing_if = "is_false")]
    pub project_axis: bool,
    pub extent: RevolveExtent<P>,
    pub operation: Operation,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub participants: Vec<BodyUid>,
    /// The body of another component that the `to_object` object is or is
    /// a face of (mitcad#762, as an extrusion's `object_links`): read in its
    /// component and moved into the revolution's coordinates by the
    /// placements at its point of the timeline.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub object_links: BTreeMap<BodyUid, OccurrenceLink>,
    /// A surface revolution (mitcad#455, `surface_sweeps.rs`): walls
    /// without caps, a new surface body.
    #[serde(default, skip_serializing_if = "is_false")]
    pub surface: bool,
    /// Sketch curves a surface revolution turns beside or instead of the
    /// profiles: open chains or closed loops; or a curve feature's curve
    /// (`{"feature": "F7"}`, mitcad#5021), where the feature has it, about
    /// the axis as it is (no `project_axis`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curves: Option<SheetCurves>,
    /// A planar face of a body as the profile instead of sketch regions
    /// (mitcad#539, as an extrusion's `profile_face`): its bounded area,
    /// holes kept, turned about the axis, found by its topological name on
    /// every recompute. By angles only (one side, full, symmetric, two
    /// sides); no `profiles`, `surface`, `curves` or `project_axis`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_face: Option<super::reference::FaceRef>,
    /// The bodies a Cut takes across components, as an extrusion's
    /// `cut_scope` (mitcad#2131): made in an assembly, it may machine the
    /// occurrences of linked and multiply placed components it includes.
    /// Kept but without effect for the other operations; None: the bodies
    /// of its own component (`participants`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut_scope: Option<super::extrude_scope::CutScope>,
    /// The sketch profiles offset in their sketch plane before they are
    /// turned (mitcad#3211, [`super::profile_offset`]), as an extrusion's
    /// `profile_offset`: only with sketch profiles of a solid revolution.
    /// An offset that carries a profile across the axis, or round an axis
    /// through the sketch plane, is refused in words.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub profile_offset: Option<super::profile_offset::ProfileOffset<P>>,
    /// A profile of sketch curves of one sketch or several instead of
    /// profile regions (mitcad#3212, as an extrusion's `profile_curves`):
    /// a solid revolution turns the areas their closed loops bound, a
    /// surface revolution their loops and open chains. No `profiles`,
    /// `curves` or `profile_face`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub profile_curves: Vec<ProfileCurves>,
    /// The walls a Cut leaves in a folded sheet's material (mitcad#3377, as
    /// an Extrude cut's, mitcad#3088, [`super::extrude::SheetWalls`]); only
    /// with the operation `cut`. None (designs before it): square in the
    /// bends the cut crosses (mitcad#1628), elsewhere the revolution's own
    /// walls, the sheet meaning lost where they are not square to the
    /// material.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet_walls: Option<super::extrude::SheetWalls>,
    /// Edges of one body as the profile (mitcad#5020, as an extrusion's
    /// `profile_edges`): closed loops in one plane bound regions (a loop
    /// inside another its hole) turned into a solid, or with `surface`
    /// their loops turned into a surface; open chains or chains in no one
    /// plane only with `surface`. No `profiles`, `curves`, `profile_curves`,
    /// `profile_face` or `project_axis`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_edges: Option<super::extrude::ProfileEdges>,
    /// Keep Appearances of a join (mitcad#5765, as an extrusion's,
    /// mitcad#5763): where the join merges several existing bodies into
    /// one, the faces of the bodies merged into it keep their looks. Left
    /// out or false: the joined body shows its own look alone; the other
    /// operations bring no other body's faces.
    #[serde(default, skip_serializing_if = "is_false")]
    pub keep_appearances: bool,
    /// New Bodies and New Components of picked curves or body edges
    /// (mitcad#7513), as an extrusion's `areas`: the number of the area each
    /// belongs to, in the order `profile_curves` or `profile_edges` list
    /// them. Given by the document; empty for profiles and other
    /// operations.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub areas: Vec<u32>,
    /// The number the next new area gets, as an extrusion's `next_area`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub next_area: u32,
}

impl<P> RevolveDef<P> {
    pub const TYPE: &'static str = "revolve";
    pub const BASE_NAME: &'static str = "Revolve";

    /// Saved targets have no effect until the operation is Cut again.
    pub(crate) fn active_cut_scope(&self) -> Option<&super::extrude_scope::CutScope> {
        (self.operation == Operation::Cut)
            .then_some(self.cut_scope.as_ref())
            .flatten()
    }

    // Written by hand: the extent maps by its kind (`extent.angle1`).
    pub fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<RevolveDef<Q>, E> {
        let extent = match &self.extent {
            RevolveExtent::Angle { angle } => RevolveExtent::Angle {
                angle: f("extent.angle", angle)?,
            },
            RevolveExtent::Full => RevolveExtent::Full,
            RevolveExtent::Symmetric { angle } => RevolveExtent::Symmetric {
                angle: f("extent.angle", angle)?,
            },
            RevolveExtent::TwoSides { angle1, angle2 } => RevolveExtent::TwoSides {
                angle1: f("extent.angle1", angle1)?,
                angle2: f("extent.angle2", angle2)?,
            },
            RevolveExtent::ToObject { object } => RevolveExtent::ToObject {
                object: object.clone(),
            },
        };
        Ok(RevolveDef {
            profiles: self.profiles.clone(),
            axis: self.axis.clone(),
            project_axis: self.project_axis,
            extent,
            operation: self.operation,
            participants: self.participants.clone(),
            object_links: self.object_links.clone(),
            surface: self.surface,
            curves: self.curves.clone(),
            profile_face: self.profile_face.clone(),
            cut_scope: self.cut_scope.clone(),
            profile_offset: self
                .profile_offset
                .as_ref()
                .map(|offset| offset.map_params(f))
                .transpose()?,
            profile_curves: self.profile_curves.clone(),
            sheet_walls: self.sheet_walls,
            profile_edges: self.profile_edges.clone(),
            keep_appearances: self.keep_appearances,
            areas: self.areas.clone(),
            next_area: self.next_area,
        })
    }

    /// The sketch of the profiles (or of the curves).
    pub fn sketch(&self) -> Option<FeatureUid> {
        self.profiles
            .first()
            .map(|p| p.sketch)
            .or_else(|| self.curves.as_ref().and_then(SheetCurves::sketch))
            .or_else(|| self.profile_curves.first().map(|c| c.sketch))
    }
}

impl<P> AreaDef for RevolveDef<P> {
    fn area_operation(&self) -> Operation {
        self.operation
    }

    fn area_profiles(&self) -> &[ProfileRef] {
        &self.profiles
    }

    fn area_profiles_mut(&mut self) -> &mut Vec<ProfileRef> {
        &mut self.profiles
    }

    fn picks(&self) -> Vec<Pick<'_>> {
        match &self.profile_edges {
            Some(edges) => Pick::of_edges(edges),
            None => Pick::of_curves(&self.profile_curves),
        }
    }

    fn retain_picks(&mut self, stays: &mut dyn FnMut() -> bool) {
        match &mut self.profile_edges {
            Some(edges) => edges.edges.retain(|_| stays()),
            None => areas::retain_curves(&mut self.profile_curves, stays),
        }
    }

    fn area_store(&self) -> (&[u32], u32) {
        (&self.areas, self.next_area)
    }

    fn area_store_mut(&mut self) -> (&mut Vec<u32>, &mut u32) {
        (&mut self.areas, &mut self.next_area)
    }
}

impl FeatureInfo for RevolveDef {
    fn references(&self) -> References {
        let mut references = References::default();
        profile_references(&self.profiles, &mut references);
        if let Some(curves) = &self.curves {
            curves.add_references(&mut references);
        }
        curve_loop::add_references(&self.profile_curves, &mut references);
        self.axis.add_to(&mut references);
        if let RevolveExtent::ToObject { object } = &self.extent {
            object.add_references(&mut references);
        }
        for body in &self.participants {
            references.body(*body);
        }
        // A body face as the profile (mitcad#539): its body and the
        // features its name refers to.
        if let Some(face) = &self.profile_face {
            face.add_references(&mut references);
        }
        // A profile of body edges (mitcad#5020): their body and edges.
        if let Some(edges) = &self.profile_edges {
            edges.add_references(&mut references);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        if self.operation.per_area() {
            areas::check(self.surface, self.profile_face.is_some())?;
        }
        // Sheet Walls (mitcad#3377): a cut's choice, as an extrusion's.
        if self.sheet_walls.is_some() && self.operation != Operation::Cut {
            return Err("only a cut chooses the walls it leaves in sheet metal".to_owned());
        }
        // Links only for the object's body (mitcad#762, as an extrusion's).
        let object_body = match &self.extent {
            RevolveExtent::ToObject { object } => object.body(),
            _ => None,
        };
        if let Some(body) = self.object_links.keys().find(|b| Some(**b) != object_body) {
            return Err(format!("body {body} is linked but not an object's"));
        }
        // Cut targets across components (mitcad#2131), as an extrusion's.
        if let Some(scope) = self.active_cut_scope() {
            if !self.participants.is_empty() {
                return Err("cut_scope requires no legacy participant list".to_owned());
            }
            if self.surface {
                return Err(
                    "a surface revolution cuts nothing, so it takes no cut_scope".to_owned(),
                );
            }
            scope.check()?;
        }
        // A profile offset (mitcad#3211): sketch profiles of a solid only.
        if self.profile_offset.is_some()
            && (self.surface || self.profile_face.is_some() || self.profiles.is_empty())
        {
            return Err(super::profile_offset::SOLID_PROFILES_ONLY.to_owned());
        }
        if let Some(face) = &self.profile_face {
            check_face_profile(self, ctx, face)?;
            check_participants(ctx, self.operation, &self.participants)?;
            self.axis.check(ctx)?;
            // Up to an object (mitcad#5751), as a sketch profile's.
            return self.check_object(ctx);
        }
        // A curve feature's curve (mitcad#5021) lies in no sketch plane to
        // project the axis into.
        if self.project_axis
            && self.curves.as_ref().is_some_and(|c| c.feature().is_some())
            && self.profiles.is_empty()
        {
            return Err(crate::notice::said(
                "a curve feature's curve lies in no sketch plane to project the axis into: turn \
                 it about the axis as it is",
                "project_axis with a curve feature's curve and no sketch profiles",
            ));
        }
        if let Some(edges) = &self.profile_edges {
            // A profile of body edges (mitcad#5020), alone.
            check_edge_profile(self, ctx, edges)?;
        } else if self.profile_curves.is_empty() {
            surface_sweeps::check_sheet_inputs(
                ctx,
                self.surface,
                self.operation,
                &self.profiles,
                self.curves.as_ref(),
                "revolution",
                false,
            )?;
        } else {
            // A profile of curves of one sketch or several (mitcad#3212),
            // alone.
            if !self.profiles.is_empty() || self.curves.is_some() {
                return Err(
                    "a profile of curves goes alone: no profiles or curves beside it".to_owned(),
                );
            }
            if self.surface && !self.operation.makes_bodies() {
                return Err("a surface revolution is a new body or a new component".to_owned());
            }
            curve_loop::check_profile_curves(ctx, &self.profile_curves)?;
        }
        check_participants(ctx, self.operation, &self.participants)?;
        self.axis.check(ctx)?;
        self.check_object(ctx)
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        check_angles(&self.extent, value)?;
        if let Some(offset) = &self.profile_offset {
            offset.check_value(value)?;
        }
        Ok(())
    }

    fn creates_bodies(&self) -> bool {
        true
    }

    fn profiles(&self) -> &[ProfileRef] {
        &self.profiles
    }

    fn new_component(&self) -> bool {
        self.operation.makes_components()
    }

    fn component_areas(&self) -> Option<Vec<u32>> {
        areas::component_areas(self)
    }

    fn tool_use(&self) -> Option<ToolUse> {
        Some(ToolUse {
            operation: self.operation,
            participants: self.participants.clone(),
        })
    }

    fn keeps_merged_appearances(&self) -> bool {
        self.keep_appearances && self.operation == Operation::Join
    }

    fn changed_bodies(&self) -> ChangedBodies {
        if self.active_cut_scope().is_some() {
            ChangedBodies::by_scope()
        } else {
            ChangedBodies::by_operation(self.operation, &self.participants)
        }
    }

    fn stored(&self) -> bool {
        true
    }

    fn names_its_bodies(&self) -> bool {
        names_participants(self.operation, &self.participants)
    }
}

fn check_angles(extent: &RevolveExtent, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
    let total = match extent {
        RevolveExtent::Angle { angle } => {
            let a = value(*angle);
            if a == 0.0 || !a.is_finite() {
                return Err(format!("the revolve angle must not be zero, got {a}"));
            }
            a.abs()
        }
        RevolveExtent::Symmetric { angle } => {
            let a = value(*angle);
            if a.is_nan() || a <= 0.0 {
                return Err(format!(
                    "the revolve angle must be greater than zero, got {a}"
                ));
            }
            2.0 * a
        }
        RevolveExtent::TwoSides { angle1, angle2 } => {
            let (a, b) = (value(*angle1), value(*angle2));
            // A negative second angle ends side two past the profile
            // (mitcad#955): the turn runs from -b to a.
            if !(a >= 0.0 && b.is_finite() && a + b > 0.0) {
                return Err(format!(
                    "the first revolve angle must not be negative and the two must add up to more than zero, got {a} and {b}"
                ));
            }
            a + b
        }
        RevolveExtent::Full | RevolveExtent::ToObject { .. } => 0.0,
    };
    if total > FULL_TURN + 1e-9 {
        return Err(format!(
            "the revolve angles add up to more than a full turn ({total} rad)"
        ));
    }
    Ok(())
}

impl RevolveDef {
    /// The revolution's bodies, by the ids the evaluation gives them.
    fn evaluate_bodies<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
    ) -> Result<FeatureOutput<K::Shape>, String> {
        // Each area by itself (mitcad#7513).
        if self.operation.per_area() {
            let uid = ctx.uid;
            let (made, labels) = self.area_tools(ctx, uid, &Transform::IDENTITY)?;
            return areas::output(ctx, made, labels);
        }
        // A Cut with a scope finds its bodies across components
        // (mitcad#2131), as an extrusion's does.
        let scope = self.active_cut_scope();
        let discovery = scope.map(|scope| scope.discover(ctx)).transpose()?;
        if let Some(face) = &self.profile_face {
            // A body face as the profile (mitcad#539).
            let tool = self.face_tool(ctx, face)?;
            if let (Some(scope), Some(discovery)) = (scope, discovery) {
                return scope.apply(ctx, discovery, tool);
            }
            let participants = participant_bodies(ctx, self.operation, &self.participants)?;
            return apply_operation(ctx, self.operation, participants, tool, "revolution");
        }
        if let Some(edges) = &self.profile_edges {
            // A profile of body edges (mitcad#5020): a surface of their
            // loops and open chains, or the solid of the areas their
            // closed loops bound.
            if self.surface {
                return self.edge_sheet(ctx, edges);
            }
            let tool = self.edge_tool(ctx, edges)?;
            if let (Some(scope), Some(discovery)) = (scope, discovery) {
                return scope.apply(ctx, discovery, tool);
            }
            let participants = participant_bodies(ctx, self.operation, &self.participants)?;
            return apply_operation(ctx, self.operation, participants, tool, "revolution");
        }
        // A surface revolution of a profile of curves (mitcad#3212) turns
        // its loops and open chains, where they lie.
        let mut curve_chains = None;
        let (sketch_frame, regions) = if self.profile_curves.is_empty() {
            match (&self.curves, self.profiles.is_empty()) {
                // A curve feature's curve (mitcad#5021), where the feature
                // has it now: turned as a profile of curves' chains are,
                // beside the profiles in their sketch's frame or alone in a
                // frame across the axis.
                (Some(SheetCurves::Feature(feature)), alone) if self.surface => {
                    curve_chains = Some(vec![feature.pieces(ctx)?]);
                    if alone {
                        let line = self.axis.resolve(ctx)?;
                        (
                            super::sheet_curves::frame_across(line.origin, line.direction)?,
                            Vec::new(),
                        )
                    } else {
                        let (sketch, regions) = profile_regions(ctx, &self.profiles)?;
                        (sketch.frame, regions)
                    }
                }
                (Some(SheetCurves::Sketch(curves)), true) => {
                    (ctx.sketch(curves.sketch)?.frame, Vec::new())
                }
                _ => {
                    let (sketch, regions) = profile_regions(ctx, &self.profiles)?;
                    (sketch.frame, regions)
                }
            }
        } else if self.surface {
            let assembled = curve_loop::assemble(ctx, &self.profile_curves)?;
            curve_chains = Some(assembled.chains()?);
            (assembled.output.frame, Vec::new())
        } else {
            let (sketch, regions) = curve_loop::profile_regions(ctx, &self.profile_curves)?;
            (sketch.frame, regions)
        };
        let participants = match scope {
            Some(_) => Vec::new(),
            None => participant_bodies(ctx, self.operation, &self.participants)?,
        };
        let Revolution {
            frame,
            axis,
            angle1,
            angle2,
            target,
        } = self.revolution(ctx, &sketch_frame)?;
        if self.surface {
            // The chains turned with the profile where side two starts
            // past it (mitcad#955).
            let moved = Transform::between_frames(&sketch_frame, &frame);
            let curve_chains = curve_chains.map(|chains| {
                chains
                    .into_iter()
                    .map(|chain| {
                        chain
                            .into_iter()
                            .map(|p| crate::sweeps::PathCurve {
                                curve: super::rib::moved_curve(&moved, &p.curve),
                                name: p.name,
                            })
                            .collect::<Vec<_>>()
                    })
                    .collect::<Vec<_>>()
            });
            return self.surface_output(
                ctx,
                frame,
                &regions,
                axis,
                angle1,
                angle2,
                target,
                curve_chains,
            );
        }
        let regions = self.offset_profiles(ctx, &sketch_frame, &axis, regions)?;
        let spec = RevolveSpec {
            feature: ctx.uid,
            frame,
            regions: &regions,
            axis,
            angle1,
            angle2,
            target,
        };
        let tool = ctx.kernel.revolve(&spec).map_err(|e| e.to_string())?;
        if let (Some(scope), Some(discovery)) = (scope, discovery) {
            return scope.apply(ctx, discovery, tool);
        }
        apply_operation(ctx, self.operation, participants, tool, "revolution")
    }
}

impl<K: Kernel> Evaluate<K> for RevolveDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let output = self.evaluate_bodies(ctx)?;
        // A New Body that was New Bodies keeps its bodies' ids (mitcad#7513).
        Ok(if self.surface {
            output
        } else {
            areas::own_ids(ctx, self, output)
        })
    }

    /// Only a table pattern's row builds the revolution again
    /// (mitcad#2691), with the row's values; other patterns move the
    /// finished tool. A revolution up to an object, of a face, of a surface
    /// or with a cut scope is moved too.
    fn placed_tool(
        &self,
        ctx: &mut EvalContext<'_, K>,
        feature: FeatureUid,
        placement: &Transform,
    ) -> Option<Result<K::Shape, String>> {
        if !ctx.rebuild_tools
            || self.surface
            || self.profile_face.is_some()
            || self.profile_edges.is_some()
            || self.active_cut_scope().is_some()
            || matches!(self.extent, RevolveExtent::ToObject { .. })
            || !placement.is_rigid()
        {
            return None;
        }
        // Each area by itself, as the original's (mitcad#7513).
        if self.operation.per_area() {
            let made = self.area_tools(ctx, feature, placement);
            return Some(made.and_then(|(made, _)| areas::together(ctx.kernel, made)));
        }
        Some(self.placed_solid(ctx, feature, placement))
    }
}

/// How a revolution turns its profiles: the profiles' frame, the axis and
/// the angles, or the object it turns up to.
struct Revolution<S> {
    frame: SketchFrame,
    axis: Axis,
    angle1: f64,
    angle2: Option<f64>,
    target: Option<Target<S>>,
}

impl RevolveDef {
    /// The solid each selected area turns into about the one axis
    /// (mitcad#7513), its faces named after `feature`; for a table
    /// pattern's copy moved by `placement`. And for picks without numbers
    /// the areas they make.
    fn area_tools<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        feature: FeatureUid,
        placement: &Transform,
    ) -> Result<areas::AreaTools<K::Shape>, String> {
        let (plane, regions, labels) = if let Some(edges) = &self.profile_edges {
            let body = ctx.surface_body(edges.body)?;
            areas::edge_areas(ctx, self, edges, &body, REVOLVE_SURFACE_ONLY)?
        } else if self.profile_curves.is_empty() {
            let (sketch, regions) = areas::profile_areas(ctx, self)?;
            refuse_curved(ctx, &self.profiles, &sketch)?;
            (sketch.frame, regions, Vec::new())
        } else {
            let (sketch, regions, labels) = areas::curve_areas(ctx, self, &self.profile_curves)?;
            (sketch.frame, regions, labels)
        };
        let turn = self.revolution(ctx, &plane)?;
        let axis = Axis {
            origin: placement.apply_point(turn.axis.origin),
            direction: placement.apply_vector(turn.axis.direction),
        };
        let made = areas::make_each(ctx, regions, |ctx, regions| {
            let regions = match &self.profile_offset {
                None => Cow::Borrowed(regions),
                Some(offset) => {
                    let moved = areas::offset_regions(ctx, &plane, regions, offset)?;
                    super::profile_offset::check_revolve_axis(&plane, &turn.axis, regions, &moved)?;
                    Cow::Owned(moved)
                }
            };
            let spec = RevolveSpec {
                feature,
                frame: placement.apply_frame(&turn.frame),
                regions: &regions,
                axis,
                angle1: turn.angle1,
                angle2: turn.angle2,
                target: turn.target.clone(),
            };
            ctx.kernel.revolve(&spec).map_err(|e| e.to_string())
        })?;
        Ok((made, labels))
    }

    /// The revolution of profiles in the frame `sketch` (their sketch's).
    fn revolution<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        sketch: &SketchFrame,
    ) -> Result<Revolution<K::Shape>, String> {
        let line = self.axis.resolve(ctx)?;
        let mut axis = Axis {
            origin: line.origin,
            direction: line.direction,
        };
        if self.project_axis {
            axis = project_axis(axis, sketch)?;
        }
        let mut values = Vec::new();
        for id in self.params_of_extent() {
            values.push((id, ctx.param(id)?));
        }
        let value = |id: ParamId| {
            values
                .iter()
                .find(|(p, _)| *p == id)
                .map_or(f64::NAN, |(_, v)| *v)
        };
        check_angles(&self.extent, &value)?;
        let mut frame = *sketch;
        let (mut angle1, mut angle2, mut target) = (0.0, None, None);
        match &self.extent {
            RevolveExtent::Angle { angle } => {
                let a = value(*angle);
                if a < 0.0 {
                    axis.direction = axis.direction.map(|v| -v);
                }
                angle1 = a.abs().min(FULL_TURN);
            }
            RevolveExtent::Full => angle1 = FULL_TURN,
            RevolveExtent::Symmetric { angle } => {
                angle1 = value(*angle);
                angle2 = Some(angle1);
            }
            RevolveExtent::TwoSides {
                angle1: one,
                angle2: two,
            } => {
                angle1 = value(*one);
                angle2 = Some(value(*two));
                // A side of nothing leaves one side.
                if angle1 == 0.0 {
                    axis.direction = axis.direction.map(|v| -v);
                    angle1 = value(*two);
                    angle2 = None;
                } else if value(*two) == 0.0 {
                    angle2 = None;
                } else if value(*two) < 0.0 {
                    // Side two ending past the profile (mitcad#955): the
                    // profile turned to where the turn starts, then one
                    // side.
                    frame = turned_frame(frame, &axis, -value(*two))?;
                    angle1 += value(*two);
                    angle2 = None;
                }
            }
            RevolveExtent::ToObject { object } => {
                target = Some(object.resolve_linked(ctx, &self.object_links)?);
            }
        }
        Ok(Revolution {
            frame,
            axis,
            angle1,
            angle2,
            target,
        })
    }

    /// The solid tool of a table pattern's row (mitcad#2691): the profiles
    /// and the axis as the row's values give them, moved by `placement`,
    /// faces named after `feature`.
    fn placed_solid<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        feature: FeatureUid,
        placement: &Transform,
    ) -> Result<K::Shape, String> {
        let (sketch, regions) = match (&self.curves, self.profiles.is_empty()) {
            // A profile of curves (mitcad#3212).
            _ if !self.profile_curves.is_empty() => {
                curve_loop::profile_regions(ctx, &self.profile_curves)?
            }
            (Some(SheetCurves::Sketch(curves)), true) => (ctx.sketch(curves.sketch)?, Vec::new()),
            _ => profile_regions(ctx, &self.profiles)?,
        };
        let revolution = self.revolution(ctx, &sketch.frame)?;
        let regions = self.offset_profiles(ctx, &sketch.frame, &revolution.axis, regions)?;
        let spec = RevolveSpec {
            feature,
            frame: placement.apply_frame(&revolution.frame),
            regions: &regions,
            axis: Axis {
                origin: placement.apply_point(revolution.axis.origin),
                direction: placement.apply_vector(revolution.axis.direction),
            },
            angle1: revolution.angle1,
            angle2: revolution.angle2,
            target: None,
        };
        ctx.kernel.revolve(&spec).map_err(|e| e.to_string())
    }

    /// A surface revolution's bodies (mitcad#455): the profiles' walls (the
    /// solid revolution without its caps), then the curves'.
    #[allow(clippy::too_many_arguments)]
    fn surface_output<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        frame: SketchFrame,
        regions: &[ProfileRegion],
        axis: Axis,
        angle1: f64,
        angle2: Option<f64>,
        target: Option<Target<K::Shape>>,
        curve_chains: Option<Vec<Vec<crate::sweeps::PathCurve>>>,
    ) -> Result<FeatureOutput<K::Shape>, String> {
        let chains = match (&self.curves, curve_chains) {
            // A profile of curves' (mitcad#3212).
            (_, Some(_)) if target.is_some() => {
                return Err(
                    "a surface revolution of curves turns by angles, not up to an object"
                        .to_owned(),
                );
            }
            (_, Some(chains)) => Some(path::wall_chains(chains.concat(), &frame)?),
            (Some(_), None) if target.is_some() => {
                return Err(
                    "a surface revolution of curves turns by angles, not up to an object"
                        .to_owned(),
                );
            }
            (Some(SheetCurves::Sketch(curves)), None) => {
                Some(surface_sweeps::chains(ctx, curves, &frame)?)
            }
            // Read as chains by `evaluate` (mitcad#5021).
            (Some(SheetCurves::Feature(feature)), None) => Some(path::wall_chains(
                super::sheet_curves::feature_curve_pieces(ctx, feature.feature)?,
                &frame,
            )?),
            (None, None) => None,
        };
        let mut spec = RevolveSpec {
            feature: ctx.uid,
            frame,
            regions,
            axis,
            angle1,
            angle2,
            target,
        };
        let mut sheets = Vec::new();
        if !regions.is_empty() {
            let tool = ctx.kernel.revolve(&spec).map_err(|e| e.to_string())?;
            sheets.push(surface_sweeps::walls(ctx, &tool)?);
        }
        if let Some(chains) = &chains {
            spec.regions = &[];
            sheets.push(
                ctx.kernel
                    .revolve_sheet(&spec, chains)
                    .map_err(|e| e.to_string())?,
            );
        }
        surface_sweeps::output(ctx, sheets)
    }
}

impl RevolveDef {
    /// The profiles offset in the sketch plane `frame` (mitcad#3211), and
    /// refused when the offset carries one across the axis or round it;
    /// the profiles as they are without an offset.
    fn offset_profiles<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        frame: &SketchFrame,
        axis: &Axis,
        regions: Vec<ProfileRegion>,
    ) -> Result<Vec<ProfileRegion>, String> {
        if self.profile_offset.is_none() {
            return Ok(regions);
        }
        let offset = super::profile_offset::offset_profiles(
            ctx,
            frame,
            regions.clone(),
            self.profile_offset.as_ref(),
        )?;
        super::profile_offset::check_revolve_axis(frame, axis, &regions, &offset)?;
        Ok(offset)
    }

    /// The object of a revolution up to one, whatever its profile: a
    /// plane, a face or a body before the feature, not a point or a line.
    fn check_object(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        if let RevolveExtent::ToObject { object } = &self.extent {
            // A point or a line is an extrusion's or a hole's object (mitcad#1329).
            if object.is_point_or_line() {
                return Err(
                    "a revolution ends at a plane, a face or a body, not a point or a line"
                        .to_owned(),
                );
            }
            object.check(ctx)?;
        }
        Ok(())
    }

    fn params_of_extent(&self) -> Vec<ParamId> {
        match &self.extent {
            RevolveExtent::Angle { angle } | RevolveExtent::Symmetric { angle } => vec![*angle],
            RevolveExtent::TwoSides { angle1, angle2 } => vec![*angle1, *angle2],
            RevolveExtent::Full | RevolveExtent::ToObject { .. } => Vec::new(),
        }
    }
}

// A planar body face as the profile (mitcad#539).

/// Checks a revolution whose profile is a body face: nothing a sketch
/// profile has besides it, the axis as it is, the face's body and the
/// features its name refers to before the feature. Every extent a sketch
/// profile takes, up to an object too (mitcad#5751), whose object is
/// checked as theirs is in [`RevolveDef::check`].
fn check_face_profile(
    def: &RevolveDef,
    ctx: &CheckContext<'_>,
    face: &super::reference::FaceRef,
) -> Result<(), String> {
    if !def.profiles.is_empty() || def.profile_edges.is_some() {
        return Err("a revolution of a body face takes no sketch profiles or edges".to_owned());
    }
    if def.surface || def.curves.is_some() || !def.profile_curves.is_empty() {
        return Err("a revolution of a body face has no surface or curves".to_owned());
    }
    if def.project_axis {
        return Err("a revolution of a body face does not project its axis".to_owned());
    }
    face.check(ctx)
}

impl RevolveDef {
    /// The tool of a revolution whose profile is a body face: the face as
    /// found on its body now (a face a sketch change renamed is found
    /// again, with a warning), turned by the kernel, its faces named after
    /// the feature. The angles as a revolution of sketch profiles takes
    /// them: a negative single angle turns the other way, a side of
    /// nothing leaves one side; up to an object (mitcad#5751) the positive
    /// way to the object as a sketch profile's revolution resolves it (with
    /// its link, read again on every recompute). A face that is gone, not
    /// planar or of a mesh body fails the feature; no other profile is
    /// taken instead.
    fn face_tool<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        face: &super::reference::FaceRef,
    ) -> Result<K::Shape, String> {
        let body = ctx.surface_body(face.body)?;
        let found = ctx.face_on(face.body, &body, &face.face)?;
        let line = self.axis.resolve(ctx)?;
        let mut axis = Axis {
            origin: line.origin,
            direction: line.direction,
        };
        let mut values = Vec::new();
        for id in self.params_of_extent() {
            values.push((id, ctx.param(id)?));
        }
        let value = |id: ParamId| {
            values
                .iter()
                .find(|(p, _)| *p == id)
                .map_or(f64::NAN, |(_, v)| *v)
        };
        check_angles(&self.extent, &value)?;
        let reverse = |axis: &mut Axis| axis.direction = axis.direction.map(|v| -v);
        let mut target = None;
        let (angle1, angle2) = match &self.extent {
            RevolveExtent::Angle { angle } => {
                let a = value(*angle);
                if a < 0.0 {
                    reverse(&mut axis);
                }
                (a.abs().min(FULL_TURN), None)
            }
            RevolveExtent::Full => (FULL_TURN, None),
            RevolveExtent::Symmetric { angle } => (value(*angle), Some(value(*angle))),
            RevolveExtent::TwoSides { angle1, angle2 } => {
                let (a, b) = (value(*angle1), value(*angle2));
                if b < 0.0 {
                    return Err(
                        "a revolution of a body face turns from the face: the second angle must not be negative"
                            .to_owned(),
                    );
                }
                if a == 0.0 {
                    reverse(&mut axis);
                    (b, None)
                } else if b == 0.0 {
                    (a, None)
                } else {
                    (a, Some(b))
                }
            }
            // Up to an object (mitcad#5751): the same target a sketch
            // profile's revolution turns to (`revolution`).
            RevolveExtent::ToObject { object } => {
                target = Some(object.resolve_linked(ctx, &self.object_links)?);
                (0.0, None)
            }
        };
        let spec = FaceRevolveSpec {
            feature: ctx.uid,
            body: &body,
            face: &found,
            key: &face.face,
            axis,
            angle1,
            angle2,
            target,
        };
        ctx.kernel
            .revolve_face(&spec)
            .map_err(super::face_refs::kernel_error)
    }
}

// Body edges as the profile (mitcad#5020).

/// Checks a revolution whose profile is edges of a body: nothing else a
/// profile could be beside them, the axis as it is, a surface a new body,
/// the edges of a body before the feature.
fn check_edge_profile(
    def: &RevolveDef,
    ctx: &CheckContext<'_>,
    edges: &super::extrude::ProfileEdges,
) -> Result<(), String> {
    if !def.profiles.is_empty() || def.curves.is_some() || !def.profile_curves.is_empty() {
        return Err(
            "a profile of body edges goes alone: no profiles, face or curves beside it".to_owned(),
        );
    }
    if def.project_axis {
        return Err("a revolution of body edges does not project its axis".to_owned());
    }
    if def.surface && !def.operation.makes_bodies() {
        return Err("a surface revolution is a new body or a new component".to_owned());
    }
    if edges.edges.is_empty() {
        return Err("select the edges of the profile".to_owned());
    }
    ctx.body(edges.body)?;
    ctx.edges(&edges.edges)
}

impl RevolveDef {
    /// The solid tool of a profile of body edges (mitcad#5020): the areas
    /// their closed loops bound in their plane, turned about the axis as a
    /// sketch's regions are, with every extent a sketch profile takes. Open
    /// or non-planar edges are refused in words (a surface's only).
    fn edge_tool<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        edges: &super::extrude::ProfileEdges,
    ) -> Result<K::Shape, String> {
        let body = ctx.surface_body(edges.body)?;
        let profile = EdgeProfile::read(ctx, edges, &body)?;
        let (plane, regions) = profile.regions(REVOLVE_SURFACE_ONLY)?;
        let Revolution {
            frame,
            axis,
            angle1,
            angle2,
            target,
        } = self.revolution(ctx, &plane)?;
        let spec = RevolveSpec {
            feature: ctx.uid,
            frame,
            regions: &regions,
            axis,
            angle1,
            angle2,
            target,
        };
        ctx.kernel.revolve(&spec).map_err(|e| e.to_string())
    }

    /// The surface of a profile of body edges (mitcad#5020): their loops
    /// and open chains turned about the axis where they lie, by angles;
    /// edges in no one plane too.
    fn edge_sheet<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        edges: &super::extrude::ProfileEdges,
    ) -> Result<FeatureOutput<K::Shape>, String> {
        let body = ctx.surface_body(edges.body)?;
        let profile = EdgeProfile::read(ctx, edges, &body)?;
        // Edges in no one plane lie in none: a plane square to the axis
        // runs them.
        let line = self.axis.resolve(ctx)?;
        let plane = profile
            .sheet_frame(Some(line.direction))
            .ok_or("the revolve axis has no direction")?;
        let Revolution {
            frame,
            axis,
            angle1,
            angle2,
            target,
        } = self.revolution(ctx, &plane)?;
        // The chains turned with the profile where side two starts past it
        // (mitcad#955).
        let moved = Transform::between_frames(&plane, &frame);
        let chain: Vec<crate::sweeps::PathCurve> = profile
            .pieces
            .into_iter()
            .map(|p| crate::sweeps::PathCurve {
                curve: super::rib::moved_curve(&moved, &p.curve),
                name: p.name,
            })
            .collect();
        self.surface_output(
            ctx,
            frame,
            &[],
            axis,
            angle1,
            angle2,
            target,
            Some(vec![chain]),
        )
    }
}

/// The sketch frame turned by `angle` about the axis (right-handed): a
/// turn that starts past the profile (two sides with a negative second
/// angle, mitcad#955) turns the profile there first.
fn turned_frame(frame: SketchFrame, axis: &Axis, angle: f64) -> Result<SketchFrame, String> {
    use crate::datum::{add, rotate, sub, unit};
    let d = unit(axis.direction).ok_or("the revolve axis has no direction")?;
    Ok(SketchFrame {
        origin: add(
            axis.origin,
            rotate(sub(frame.origin, axis.origin), d, angle),
        ),
        x_axis: rotate(frame.x_axis, d, angle),
        y_axis: rotate(frame.y_axis, d, angle),
    })
}

/// The geometry's refusals of a sketch profile (`revolve.cpp`) and of a body
/// face (`face_revolve.cpp`) that reaches past the axis, listed here as whole
/// messages with the size as their value, so that each is a template of the
/// model's messages, as Offset Face's
/// [`super::offset_face::GEOMETRY_REFUSALS`] (mitcad#6110). The geometry is
/// C++, whose texts the template list is not made from; without these a
/// person reading another language saw them in English. A test checks that
/// the geometry still says them, and no others.
pub const GEOMETRY_REFUSALS: [&str; 4] = [
    "a profile reaches {}\u{a0}mm past the revolve axis; it can only turn less than half a turn",
    "a profile reaches {}\u{a0}mm past the revolve axis, and the turn up to the object is half a turn or more",
    "the face reaches {}\u{a0}mm past the revolve axis; it can only turn less than half a turn",
    "the face reaches {}\u{a0}mm past the revolve axis, and the turn up to the object is half a turn or more",
];

#[cfg(test)]
mod tests {
    use super::GEOMETRY_REFUSALS;

    /// The messages a C++ source makes as `"<before>" +
    /// detail::overhang_text(…) + "<after>"`, in its order, the size and its
    /// unit written as the listed refusals write them.
    fn overhang_messages(source: &str) -> Vec<String> {
        let source = source.split_whitespace().collect::<Vec<_>>().join(" ");
        let parts: Vec<&str> = source.split("\" + detail::overhang_text(").collect();
        parts
            .windows(2)
            .map(|pair| {
                let before = pair[0].rsplit('"').next().unwrap_or_default();
                let after = pair[1]
                    .split_once(") + \"")
                    .and_then(|(_, text)| text.split_once('"'))
                    .map_or("", |(text, _)| text);
                format!("{before}{{}}\u{a0}mm{after}")
            })
            .collect()
    }

    /// The refusals listed are the geometry's (mitcad#6110): every message
    /// with an overhang in `revolve.cpp` and `face_revolve.cpp`, whole, and
    /// the no-break space and unit that `overhang_text` puts after the size.
    #[test]
    fn the_listed_refusals_are_the_geometrys() {
        let profiles = include_str!("../../../../geometry/src/revolve.cpp");
        let faces = include_str!("../../../../geometry/src/face_revolve.cpp");
        assert!(
            profiles.contains(r#"return out + "\xC2\xA0mm";"#),
            "overhang_text no longer ends with a no-break space and mm"
        );
        let mut said = overhang_messages(profiles);
        said.extend(overhang_messages(faces));
        assert_eq!(said, GEOMETRY_REFUSALS);
    }
}
