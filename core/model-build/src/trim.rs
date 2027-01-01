// SPDX-License-Identifier: MIT
//! Trim/Extend (mitcad#8196; `reference/build.md`, "BUILD: profile
//! assemblies", *Ends trimmed to a face*): `build_trim` cuts the ends of
//! several profiles to one face or plane, or a gap short of it, whatever
//! angle each meets it at. A profile that passes the face is shortened, one
//! that does not reach it lengthened; its other end stays.
//!
//! The end keeps to the face afterwards: the feature that measures the
//! profile's length measures the cut with it (`features/end_trim.rs` of the
//! model). A member along a line or an edge has it in its edge frame, at
//! either end, and still follows its line; any other profile in its bound
//! length, at the end its joint does not hold.
//!
//! The face must come before the profile in the timeline. Where it was
//! placed later, the profile's features move to after it, with what reads
//! them; a face that itself follows from the profile is refused as a
//! cycle. All members are planned before any is changed, and all change in
//! one undo step or none does ([`TrimBuild::plan_trims`]).

use std::collections::BTreeSet;

use serde::Deserialize;

use crate::conditions::{drop_mitre_angles, uncut_box};
use crate::cope::uncope;
use crate::edge::along_of;
use crate::end_cap::EndCapCrateOps;
use crate::geometry::{V3, Z, dot, inverse, norm, sub};
use crate::parts::{PartInfo, as_input};
use crate::place::{
    BindInput, EditCrateOps, EditInput, EndFrom, RayPlan, add_bound, current_bounds, detach,
    edit_bound, edit_part, joint_slide_param, refuse,
};
use crate::prelude::*;
use crate::{BuildItem, BuildRole, connection};
use mitcad_model::expr::Unit;
use mitcad_model::features::bound_length::{BoundMode, BoundTo, RayDirection};
use mitcad_model::features::derived_part::EndCut;
use mitcad_model::features::edge_frame::{END, EdgeFrameDef, EdgeOffsets, START, edge_run};
use mitcad_model::features::end_cap::CapEnd;
use mitcad_model::features::end_trim::{
    Cut, EdgeTrim, TrimCut, TrimMember, can_measure, trim_cut, turned_lean,
};
use mitcad_model::features::{FeatureDef, GeomRef, JointOrigin, OccurrencePath, ValueInput};
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::internal::build::value_in;
use mitcad_model::internal::features::{target_plane, turned_end_plane};
use mitcad_model::joints::Motion;
use mitcad_model::kernel::{BoundingBox, Kernel};
use mitcad_model::parameters::ParamId;
use mitcad_model::transform::Transform;
use mitcad_model::{DocState, Document, ModelError};

/// How near an end must come to the face to be on it, mm.
const ON_FACE: f64 = 1e-6;

/// A profile to trim: a BUILD part (uid or name) and its end; the end
/// nearer to the face when left out.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrimAt {
    pub component: String,
    #[serde(default)]
    pub end: Option<EndFrom>,
}

/// `build_trim`'s fields.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrimInput {
    /// The flat face, plane or profile's end the ends are cut to.
    pub to: BindInput,
    pub members: Vec<TrimAt>,
    /// How far the ends stay off the face, square to it; 0 without it.
    #[serde(default)]
    pub gap: Option<ValueInput>,
}

/// Why a profile is not trimmed: the component it is about and the refusal
/// in words.
pub type TrimRefusal = (Option<ComponentUid>, String);

/// What `build_trim` did: each profile's plan, and warnings in words.
pub type Trimmed = (Vec<TrimPlan>, Vec<String>);

/// What trimming one profile is, points in the design's coordinates.
#[derive(Debug, Clone)]
pub struct TrimPlan {
    pub component: ComponentUid,
    pub name: String,
    /// Its path from the BUILD host.
    pub path: Vec<OccurrenceUid>,
    pub end_b: bool,
    /// Its length now and then, mm.
    pub before: f64,
    pub after: f64,
    /// The cut's angle from square, radians.
    pub angle: f64,
    /// Where its axis ends now and then.
    pub from: V3,
    pub to: V3,
    /// The corners of its section on the cut, in order round it.
    pub outline: [V3; 4],
    /// Its end has a cope that is taken off.
    pub coped: bool,
    part: FeatureUid,
    length_name: String,
    member: TrimMember,
    cut: Cut,
    how: How,
}

/// Which feature measures the end.
#[derive(Debug, Clone)]
enum How {
    /// Its edge frame.
    Along {
        frames: FeatureUid,
        /// Where the end's long point is from the line's end there.
        offset: f64,
        /// Where its other end is from the line's other end, when its length
        /// does not run to the frame's end yet.
        other: Option<f64>,
    },
    /// Its bound length.
    Free,
}

/// A trimmed end as it is now.
#[derive(Debug, Clone, PartialEq)]
pub struct TrimNow {
    pub component: ComponentUid,
    pub end_b: bool,
    /// The face, on its path from the BUILD host.
    pub to: BoundTo,
    /// The gap, by its parameter.
    pub gap: Option<ParamId>,
}

/// The document's trim methods, as an extension trait (mitcad#777).
pub trait TrimBuild<K: Kernel> {
    /// What `build_trim` would do to each profile, or why it refuses it.
    fn plan_trims(
        &self,
        input: &TrimInput,
    ) -> Result<Vec<Result<TrimPlan, TrimRefusal>>, ModelError>;

    /// Trims the profiles (`build_trim`), all in one undo step or none.
    /// Returns what was planned and, in words, the connections that could
    /// not follow.
    fn build_trim(&mut self, input: &TrimInput) -> Result<Trimmed, ModelError>;

    /// The face an end is trimmed to, if it is.
    fn trim_on(&self, component: ComponentUid, end_b: bool) -> Option<TrimNow>;
}

/// The target as the planning of every profile sees it.
struct TrimTarget {
    path: Vec<OccurrenceUid>,
    /// Its plane in the host's coordinates.
    plane: (V3, V3),
    /// What makes the face and places what it is on.
    needs: BTreeSet<FeatureUid>,
    /// What the face is on, in words.
    name: String,
}

/// The planning's own methods of the document (mitcad#777).
trait TrimCrateOps<K: Kernel> {
    fn trim_target(&self, to: &BindInput) -> Result<TrimTarget, ModelError>;
    fn plan_trim(
        &self,
        at: &TrimAt,
        target: &TrimTarget,
        gap: f64,
    ) -> Result<TrimPlan, TrimRefusal>;
    fn trim_member(&self, info: &PartInfo, held_b: bool) -> Option<TrimMember>;
    fn measuring_set(&self, component: ComponentUid) -> BTreeSet<FeatureUid>;
    fn stands(&self) -> Vec<(ComponentUid, String, [V3; 2])>;
}

fn letter(end_b: bool) -> &'static str {
    if end_b { "B" } else { "A" }
}

fn cap_end(end_b: bool) -> CapEnd {
    if end_b { CapEnd::B } else { CapEnd::A }
}

/// Where along the axis the plane `(point, normal)` is at a place across it.
fn height((point, normal): (V3, V3), x: f64, y: f64) -> f64 {
    point[2] - (normal[0] * (x - point[0]) + normal[1] * (y - point[1])) / normal[2]
}

/// The corners of a section, in order round it.
fn corners(s: &[f64; 4]) -> [[f64; 2]; 4] {
    [[s[0], s[2]], [s[1], s[2]], [s[1], s[3]], [s[0], s[3]]]
}

/// A box's extent across the axis, `[x min, x max, y min, y max]`.
fn section_of(b: &BoundingBox) -> [f64; 4] {
    [b.min[0], b.max[0], b.min[1], b.max[1]].map(|v| (v * 1e9).round() / 1e9)
}

/// The frame a profile is placed by, its end B (`held_b`) or A, with that
/// end at z = 0.
fn mount_at(info: &PartInfo, held_b: bool) -> Option<Transform> {
    let mut mount = *info.mount(if held_b { "end_b" } else { "end_a" })?;
    if held_b {
        mount.translation[2] -= info.length?.1;
    }
    Some(mount)
}

/// The features that place the occurrences of `path`, a path from the BUILD
/// host `host`.
fn placing(state: &DocState, path: &[OccurrenceUid]) -> BTreeSet<FeatureUid> {
    let mut out = BTreeSet::new();
    let built: BTreeSet<FeatureUid> = state
        .assembly
        .components
        .iter()
        .filter_map(|c| c.build.as_ref()?.joint)
        .collect();
    // What names something inside a flexible occurrence moves that alone,
    // not the occurrence and the rest of it (a frame along sketch lines is
    // one, its members placed by joints from outside).
    let moved = |named: &[OccurrenceUid]| {
        let assembly = &state.assembly;
        named.iter().filter(|o| path.contains(o)).any(|o| {
            assembly.occurrence(*o).is_none_or(|outer| {
                outer.flexible.is_none()
                    || !named.iter().any(|inner| {
                        assembly
                            .occurrence(*inner)
                            .is_some_and(|inner| inner.parent == outer.component)
                    })
            })
        })
    };
    for entry in &state.features {
        let places = match &entry.def {
            // A Build part is on its joint's side a; any other joint may
            // move either side.
            FeatureDef::Joint(j) => {
                let on = |o: &JointOrigin| moved(&o.occurrence.0);
                on(&j.a) || (!built.contains(&entry.uid) && on(&j.b))
            }
            FeatureDef::AsBuiltJoint(_)
            | FeatureDef::RigidGroup(_)
            | FeatureDef::ConstraintSet(_)
            | FeatureDef::MoveOccurrence(_)
            | FeatureDef::CapturePosition(_) => moved(
                &mitcad_model::internal::joints::referenced_occurrences(&entry.def),
            ),
            _ => false,
        };
        if places {
            out.insert(entry.uid);
        }
    }
    out
}

impl<K: Kernel> TrimCrateOps<K> for Document<K> {
    fn trim_target(&self, to: &BindInput) -> Result<TrimTarget, ModelError> {
        let path = self.path_from_host(&to.occurrence)?;
        let component = mitcad_model::internal::joints::path_component(
            self.assembly(),
            self.build_host(),
            &path,
        )
        .map_err(refuse)?;
        let (point, normal) = target_plane(&mut self.resolver(), &to.geometry).map_err(refuse)?;
        let placed = self.path_transform(&path);
        let mut references = mitcad_model::features::References::default();
        to.geometry.add_to(&mut references);
        let mut needs = references.features;
        needs.extend(placing(self.state(), &path));
        Ok(TrimTarget {
            plane: (placed.apply_point(point), placed.apply_vector(normal)),
            path,
            needs,
            name: self.assembly().name(component),
        })
    }

    /// What a trim keeps of a profile, held by its end B (`held_b`) or A.
    fn trim_member(&self, info: &PartInfo, held_b: bool) -> Option<TrimMember> {
        let bounds = uncut_box(self, info).or_else(|| self.part_bounds(info.component))?;
        Some(TrimMember {
            section: section_of(&bounds),
            mount: mount_at(info, held_b)?,
        })
    }

    /// The features that make a profile's length, its body and its place.
    fn measuring_set(&self, component: ComponentUid) -> BTreeSet<FeatureUid> {
        let mut out: BTreeSet<FeatureUid> = current_bounds(self.state(), component)
            .into_iter()
            .collect();
        if let Some(along) = along_of(self, component) {
            out.insert(along.frames);
        }
        if let Some(info) = self.part_info(component) {
            out.extend(info.part);
            out.extend(info.record.joint);
        }
        out
    }

    /// Both ends of the axis of every profile, in the host's coordinates.
    fn stands(&self) -> Vec<(ComponentUid, String, [V3; 2])> {
        crate::end_meets::EndMeetsCrateOps::end_profiles(self)
            .into_iter()
            .map(|p| {
                let length = p.info.length.map_or(0.0, |(_, l)| l);
                let ends = [[0.0; 3], [0.0, 0.0, length]].map(|e| p.world.apply_point(e));
                (p.info.component, p.info.name, ends)
            })
            .collect()
    }

    fn plan_trim(
        &self,
        at: &TrimAt,
        target: &TrimTarget,
        gap: f64,
    ) -> Result<TrimPlan, TrimRefusal> {
        let component = self
            .component_by_ref(&at.component)
            .map_err(|e| (None, e.to_string()))?;
        let fail = |text: String| (Some(component), text);
        let named = self.assembly().name(component);
        let info = self
            .part_info(component)
            .ok_or_else(|| fail(format!("{named} is no part of the Build tab")))?;
        let name = info.name.clone();
        if info.meta.role != BuildRole::Profile || !info.is_cut_to_length() {
            return Err(fail(format!(
                "{name} is no profile cut to length: only a profile's end is trimmed"
            )));
        }
        let (Some(part), Some((_, length)), Some(length_name)) = (
            info.part,
            info.length,
            info.meta.length.as_ref().map(|l| l.parameter.clone()),
        ) else {
            return Err(fail(format!("{name} has no length to change")));
        };
        let path = self.placed_in_host(component).ok_or_else(|| {
            fail(format!(
                "{name} is not in {}, where the Build tab places components",
                self.assembly().name(self.build_host())
            ))
        })?;
        if path.iter().all(|o| target.path.contains(o)) {
            return Err(fail(format!(
                "the face is on {name} itself: a profile is trimmed to another component's face"
            )));
        }
        if self.assembly().occurrences_of(component).count() > 1 {
            return Err(fail(format!(
                "{name} is placed several times: trimming it would cut every one of them"
            )));
        }
        if info.record.set.is_some() || self.set_members(component).len() > 1 {
            return Err(fail(format!(
                "{name} is one of a spaced set, whose members are all alike"
            )));
        }
        if info.record.frame.is_some() && self.lines_frame(component).is_none() {
            return Err(fail(format!(
                "{name} is a member of a timber frame, which is laid out as a whole"
            )));
        }
        if crate::tilt::is_tilted(info.record.tilt) {
            return Err(fail(format!(
                "{name} is tilted on its slot, which cuts its ends: set its tilt to 0 first"
            )));
        }
        // Which ends can be cut, and how the profile is held.
        let along = along_of(self, component);
        let mut held_b = false;
        let mut free = vec![false, true];
        if along.is_none() {
            if let Some(joint) = info.record.joint {
                let Some(FeatureDef::Joint(j)) = self.feature(joint).map(|e| &e.def) else {
                    return Err(fail(format!("{name}'s joint is gone")));
                };
                held_b = match &j.a.geometry {
                    GeomRef::Mount { name, .. } if name == "end_a" => false,
                    GeomRef::Mount { name, .. } if name == "end_b" => true,
                    _ => {
                        return Err(fail(format!(
                            "{name} is not placed with an end: its length cannot be changed at one"
                        )));
                    }
                };
                if !can_measure(j) {
                    return Err(fail(format!(
                        "{name}'s joint does not say how it stands: trim a profile placed on a \
                         side, an end, a plane or a line"
                    )));
                }
            }
            free = vec![!held_b];
        }
        let member = self
            .trim_member(&info, held_b)
            .ok_or_else(|| fail(format!("{name} has no section to cut")))?;
        let world = self.path_transform(&path);
        let own = inverse(&world);
        let plane = (
            own.apply_point(target.plane.0),
            own.apply_vector(target.plane.1),
        );
        let asked = at.end.map(|e| e == EndFrom::B);
        if let Some(end_b) = asked
            && !free.contains(&end_b)
        {
            return Err(fail(format!(
                "{name} is placed by its End {}: trim its End {}, the other one stays where it is",
                letter(end_b),
                letter(!end_b)
            )));
        }
        // Each end's cut and how long the profile is with it.
        let mut cuts = Vec::new();
        for end_b in free.into_iter().filter(|b| asked.is_none_or(|a| a == *b)) {
            let cut = trim_cut(plane.0, plane.1, &member.section, end_b, gap)
                .map_err(|e| fail(format!("{name}: {e}")))?;
            let after = if end_b { cut.z } else { length - cut.z };
            cuts.push((end_b, cut, after));
        }
        // The nearer end that leaves something of it.
        let (end_b, cut, after) = cuts
            .iter()
            .filter(|(_, _, after)| *after > ON_FACE)
            .min_by(|a, b| (a.2 - length).abs().total_cmp(&(b.2 - length).abs()))
            .copied()
            .ok_or_else(|| {
                fail(format!(
                    "the face leaves nothing of {name}: it is at or behind its other end"
                ))
            })?;
        if let Some(problem) = info.meta.length.as_ref().and_then(|l| l.outside(after)) {
            return Err(fail(format!("{name}: {problem}")));
        }
        // The other end stays whole.
        let square = |b: bool| {
            (
                [0.0, 0.0, if b { length } else { 0.0 }],
                [0.0, 0.0, if b { 1.0 } else { -1.0 }],
            )
        };
        let other = end_plane_now(self, &info, !end_b, length).unwrap_or_else(|| square(!end_b));
        let new = turned_end_plane(
            None,
            end_b,
            cut.z,
            cut.angle,
            turned_lean(cut.turn),
            Some(cut.low),
        )
        .ok_or_else(|| fail(format!("{name}: the face has no direction")))?;
        // (An end A's plane is given at z = 0.)
        let new = if end_b {
            new
        } else {
            ([new.0[0], new.0[1], cut.z], new.1)
        };
        let reach = |[x, y]: [f64; 2]| {
            let between = height(new, x, y) - height(other, x, y);
            if end_b { between } else { -between }
        };
        if corners(&member.section)
            .into_iter()
            .any(|c| reach(c) <= ON_FACE)
        {
            return Err(fail(format!(
                "the face cuts through End {} of {name}, which has to stay as it is",
                letter(!end_b)
            )));
        }
        // What is on the end.
        let end = cap_end(end_b);
        if self.end_cap_on(component, end).is_some() {
            return Err(fail(format!(
                "End {} of {name} has an end cap: remove it before trimming",
                letter(end_b)
            )));
        }
        if let Some(plate) = crate::frame_plate::plate_on_end(self, part, end) {
            return Err(fail(format!(
                "End {} of {name} has a plate: {}",
                letter(end_b),
                self.assembly().name(plate)
            )));
        }
        if let Some(other) = self.on_end(part, end, info.record.joint) {
            return Err(fail(format!(
                "{other} is placed on End {} of {name} and would move with it",
                letter(end_b)
            )));
        }
        let how = match &along {
            None => How::Free,
            Some(along) => {
                let Some(entry) = self.feature(along.frames) else {
                    return Err(fail(format!("{name}'s line is gone")));
                };
                let FeatureDef::EdgeFrame(def) = &entry.def else {
                    return Err(fail(format!("{name}'s line is gone")));
                };
                if entry.component != self.build_host() {
                    return Err(fail(format!(
                        "{name} was placed along its line in {}: activate it first",
                        self.assembly().name(entry.component)
                    )));
                }
                // Trimming its End A moves what is placed along it.
                if !end_b && let Some(other) = stands_on(self, part, component) {
                    return Err(fail(format!(
                        "{other} stands on {name}, measured from its End A, and would move with \
                         it: trim End B, or flip {name} first"
                    )));
                }
                let run = {
                    let value = |id: Option<ParamId>| {
                        id.and_then(|id| self.parameters().value(id)).unwrap_or(0.0)
                    };
                    let whole = EdgeOffsets {
                        inset: value(def.inset),
                        start: 0.0,
                        end: 0.0,
                        lift: value(def.lift),
                        reversed: def.reversed,
                    };
                    edge_run(&mut self.resolver(), &def.edge, def.face.as_ref(), &whole)
                        .map_err(|e| fail(format!("{name}: {e}")))?
                };
                let base = self.path_transform(&def.occurrence.0).after(&run.start);
                // Along the line from its start.
                let on_line = |z: f64| {
                    let p = inverse(&base).apply_point(world.apply_point([0.0, 0.0, z]));
                    p[2]
                };
                let offset = if end_b {
                    run.edge_length - on_line(cut.z)
                } else {
                    on_line(cut.z)
                };
                // Its length runs from the frame's start: with End A moved,
                // End B stays only where the length ends at a place of its
                // own.
                let bound = current_bounds(self.state(), component)
                    .first()
                    .and_then(|b| self.feature(*b));
                let other = (!end_b && bound.is_none()).then(|| run.edge_length - on_line(length));
                How::Along {
                    frames: along.frames,
                    offset,
                    other,
                }
            }
        };
        let design = self.host_placement().after(&world);
        let axis = |plane: (V3, V3)| design.apply_point([0.0, 0.0, height(plane, 0.0, 0.0)]);
        let now = end_plane_now(self, &info, end_b, length).unwrap_or_else(|| square(end_b));
        Ok(TrimPlan {
            component,
            path,
            end_b,
            before: length,
            after,
            angle: cut.angle,
            from: axis(now),
            to: axis(new),
            outline: corners(&member.section)
                .map(|[x, y]| design.apply_point([x, y, height(new, x, y)])),
            coped: crate::cope::CopeBuild::cope_on(self, component, end).is_some(),
            name,
            part,
            length_name,
            member,
            cut,
            how,
        })
    }
}

/// The plane an end is cut by now, in the part's coordinates; None for a
/// square one.
fn end_plane_now<K: Kernel>(
    doc: &Document<K>,
    info: &PartInfo,
    end_b: bool,
    length: f64,
) -> Option<(V3, V3)> {
    let params = doc.parameters();
    let cut = info.ends()?.end(end_b)?;
    let angle = params.value(cut.angle).filter(|a| *a > 1e-12)?;
    let i = usize::from(end_b);
    let lean = match info.end_turns[i] {
        Some(turn) => turned_lean(turn),
        None => info.end_tilts[i].unwrap_or_default().lean(),
    };
    let bounds = uncut_box(doc, info).or_else(|| doc.part_bounds(info.component))?;
    let low = cut.low.and_then(|id| params.value(id));
    turned_end_plane(Some(&bounds), end_b, length, angle, lean, low)
}

/// Another profile placed on a side of the part `part`, `component`'s.
fn stands_on<K: Kernel>(
    doc: &Document<K>,
    part: FeatureUid,
    component: ComponentUid,
) -> Option<String> {
    doc.build_parts_info().into_iter().find_map(|other| {
        if other.component == component || other.meta.role != BuildRole::Profile {
            return None;
        }
        let FeatureDef::Joint(j) = &doc.feature(other.record.joint?)?.def else {
            return None;
        };
        // (What is on its End B stays there with it.)
        matches!(&j.b.geometry, GeomRef::Mount { feature, name }
            if *feature == part && name != "end_b")
        .then_some(other.name)
    })
}

impl<K: Kernel> TrimBuild<K> for Document<K> {
    fn plan_trims(
        &self,
        input: &TrimInput,
    ) -> Result<Vec<Result<TrimPlan, TrimRefusal>>, ModelError> {
        let gap = match &input.gap {
            Some(value) => value_in(self, value, Unit::MM)?,
            None => 0.0,
        };
        if gap.is_nan() || gap < 0.0 {
            return Err(refuse(
                "Gap must be zero or more: an end stops at the face or short of it",
            ));
        }
        let target = self.trim_target(&input.to)?;
        let mut plans: Vec<Result<TrimPlan, TrimRefusal>> = Vec::new();
        for at in &input.members {
            let plan = self.plan_trim(at, &target, gap).and_then(|plan| {
                // A face that follows from the profile (its own length bound
                // to it, or placed on it).
                let moving = self
                    .state()
                    .with_readers(&self.measuring_set(plan.component));
                if target.needs.iter().any(|f| moving.contains(f)) {
                    return Err((
                        Some(plan.component),
                        format!(
                            "{} follows from {}: the one cannot be trimmed to the other (a cycle)",
                            target.name, plan.name
                        ),
                    ));
                }
                Ok(plan)
            });
            // A profile picked twice.
            if let Ok(p) = &plan
                && let Some(Ok(before)) = plans
                    .iter()
                    .find(|q| q.as_ref().is_ok_and(|q| q.component == p.component))
            {
                if before.end_b != p.end_b {
                    let text = format!(
                        "both ends of {} are picked: one face is at one end of a profile",
                        p.name
                    );
                    plans.push(Err((Some(p.component), text)));
                }
                continue;
            }
            plans.push(plan);
        }
        Ok(plans)
    }

    fn build_trim(&mut self, input: &TrimInput) -> Result<Trimmed, ModelError> {
        if input.members.is_empty() {
            return Err(refuse("pick the profiles to trim or extend"));
        }
        let mut plans = Vec::new();
        for plan in self.plan_trims(input)? {
            plans.push(plan.map_err(|(_, text)| refuse(text))?);
        }
        let host = self.build_host();
        self.state().editable(host)?;
        let target = self.trim_target(&input.to)?;
        let gap = match &input.gap {
            Some(value) => value_in(self, value, Unit::MM)?,
            None => 0.0,
        };
        // Everything after the face that has to be: the profiles' features
        // with what reads them.
        let mut moving = BTreeSet::new();
        for plan in &plans {
            moving.extend(self.measuring_set(plan.component));
        }
        let moving = self.state().with_readers(&moving);
        let last = target
            .needs
            .iter()
            .filter_map(|f| Some((self.state().position(*f)?, *f)))
            .max()
            .map(|(_, f)| f);
        let to = BoundTo {
            occurrence: OccurrencePath(target.path.clone()),
            geometry: input.to.geometry.clone(),
        };
        let mut rays = Vec::new();
        for plan in &plans {
            let info = self
                .part_info(plan.component)
                .ok_or_else(|| refuse(format!("{} is gone", plan.name)))?;
            let slide = info.record.joint;
            rays.push(match &plan.how {
                How::Free => Some((self.part_ray(&info)?, slide)),
                How::Along { .. } => None,
            });
        }
        let copes: Vec<Option<(FeatureUid, FeatureUid)>> = plans
            .iter()
            .map(|p| {
                crate::cope::CopeBuild::cope_on(self, p.component, cap_end(p.end_b))
                    .map(|c| (c.feature, c.def.member))
            })
            .collect();
        let worked: BTreeSet<FeatureUid> = self
            .features()
            .filter(|e| self.status(e.uid).is_some_and(|s| s.is_ok()))
            .map(|e| e.uid)
            .collect();
        let before = self.stands();
        let label = match plans.as_slice() {
            [one] => format!("Trim/Extend {}", one.name),
            more => format!("Trim/Extend x{}", more.len()),
        };
        let depth = self.undo_depth();
        let warnings = self.taken_back_if_failed(|doc| {
            doc.apply_checked(
                |state| {
                    for (cope, part) in copes.iter().flatten() {
                        uncope(state, *cope, *part)?;
                    }
                    if let Some(last) = last {
                        let end = state.require(last)?;
                        if moving
                            .iter()
                            .any(|f| state.position(*f).is_some_and(|p| p < end))
                        {
                            *state = state.moved_after(&moving, last)?;
                        }
                    }
                    for (plan, ray) in plans.iter().zip(&rays) {
                        write_trim(state, plan, &to, input.gap.as_ref(), ray.as_ref(), host)?;
                    }
                    Ok((label.clone(), ()))
                },
                |state, result| {
                    for feature in &result.results {
                        if worked.contains(&feature.uid)
                            && let Some(error) = feature.status.failure()
                        {
                            let name = state
                                .entry(feature.uid)
                                .map_or_else(|| feature.uid.to_string(), |e| e.name.clone());
                            return Err(refuse(format!(
                                "{name} would fail: {}",
                                error.agent_text()
                            )));
                        }
                    }
                    Ok(())
                },
            )?;
            // The connections of the profiles follow their ends
            // (mitcad#7472).
            let parts: BTreeSet<ComponentUid> = plans.iter().map(|p| p.component).collect();
            let connected = doc.assembly().components.iter().any(|c| {
                c.build
                    .as_ref()
                    .is_some_and(|b| b.connection.is_some() || !b.threads.is_empty())
            });
            let warnings = if connected {
                connection::ConnectionBuild::refresh_connections(doc, &parts)?
            } else {
                Vec::new()
            };
            doc.merge_undo(depth, &label);
            check_trimmed(doc, &plans, &target, gap, &before)?;
            Ok::<_, ModelError>(warnings)
        })?;
        Ok((plans, warnings))
    }

    fn trim_on(&self, component: ComponentUid, end_b: bool) -> Option<TrimNow> {
        let part = self.part_info(component)?.part?;
        trim_of(self.state(), part, end_b)
    }
}

/// Whether an end of the derived part `part` is trimmed: its cut's lean is
/// measured by the feature that keeps it to the face.
pub(crate) fn is_trimmed(state: &DocState, part: FeatureUid, end_b: bool) -> bool {
    let Some(FeatureDef::DerivedPart(def)) = state.entry(part).map(|e| &e.def) else {
        return false;
    };
    def.ends
        .end(end_b)
        .and_then(|cut| cut.turn_angle)
        .is_some_and(|id| state.parameters.is_reference(id))
}

/// The edge frames a profile's record lists.
fn frames_of(state: &DocState, component: ComponentUid) -> Vec<FeatureUid> {
    let record = state
        .assembly
        .component(component)
        .and_then(|c| c.build.as_ref());
    record
        .into_iter()
        .flat_map(|r| &r.adds)
        .filter_map(|item| match item {
            BuildItem::Feature(f)
                if matches!(
                    state.entry(*f).map(|e| &e.def),
                    Some(FeatureDef::EdgeFrame(_))
                ) =>
            {
                Some(*f)
            }
            _ => None,
        })
        .collect()
}

/// The trim of an end of the derived part `part`, if it has one.
pub(crate) fn trim_of(state: &DocState, part: FeatureUid, end_b: bool) -> Option<TrimNow> {
    if !is_trimmed(state, part, end_b) {
        return None;
    }
    let component = state.entry(part)?.component;
    let along = frames_of(state, component).into_iter().find_map(|frames| {
        let FeatureDef::EdgeFrame(def) = &state.entry(frames)?.def else {
            return None;
        };
        let (_, trim) = def.trims().find(|(b, _)| *b == end_b)?;
        Some(TrimNow {
            component,
            end_b,
            to: BoundTo {
                occurrence: trim.occurrence.clone(),
                geometry: trim.geometry.clone(),
            },
            gap: trim.cut.gap,
        })
    });
    along.or_else(|| {
        current_bounds(state, component)
            .into_iter()
            .find_map(|bound| {
                let FeatureDef::BoundLength(b) = &state.entry(bound)?.def else {
                    return None;
                };
                Some(TrimNow {
                    component,
                    end_b,
                    to: b.to.clone(),
                    gap: b.trim.as_ref()?.gap,
                })
            })
    })
}

/// Writes one profile's trim in `state`, as planned.
fn write_trim(
    state: &mut DocState,
    plan: &TrimPlan,
    to: &BoundTo,
    gap: Option<&ValueInput>,
    ray: Option<&(RayPlan, Option<FeatureUid>)>,
    host: ComponentUid,
) -> Result<(), ModelError> {
    let gap = gap
        .filter(|g| !matches!(g, ValueInput::Number(v) if *v == 0.0))
        .cloned();
    // A face it is trimmed to already changes; what is measured stays the
    // parameters it has.
    let cut = |old: Option<TrimCut<ValueInput>>| match old {
        Some(old) => TrimCut {
            member: plan.member,
            gap: gap.clone(),
            ..old
        },
        None => TrimCut {
            member: plan.member,
            gap: gap.clone(),
            angle: ValueInput::Number(plan.cut.angle),
            turn_angle: ValueInput::Number(plan.cut.turn),
            low: ValueInput::Number(plan.cut.low),
        },
    };
    let measured: [ParamId; 3] = match &plan.how {
        How::Along {
            frames,
            offset,
            other,
        } => {
            let entry = state
                .entry(*frames)
                .ok_or(ModelError::NoSuchFeature(*frames))?;
            let FeatureDef::EdgeFrame(mut def) = as_input(&entry.def, &state.parameters) else {
                return Err(refuse(format!("{}'s line is gone", plan.name)));
            };
            set_edge_trim(&mut def, plan.end_b, |old| {
                let (old_cut, old_offset) = match old {
                    Some(old) => (Some(old.cut), old.offset),
                    None => (None, ValueInput::Number(*offset)),
                };
                Some(EdgeTrim {
                    occurrence: to.occurrence.clone(),
                    geometry: to.geometry.clone(),
                    cut: cut(old_cut),
                    offset: old_offset,
                })
            });
            // Its End B stays where it is.
            if let Some(other) = other {
                def.end = (other.abs() > 1e-9).then_some(ValueInput::Number(*other));
                def.end_meets = None;
            }
            state.edit_feature(*frames, &FeatureDef::EdgeFrame(def))?;
            run_to_end(state, plan, *frames, host, plan.end_b || other.is_some())?;
            let Some(FeatureDef::EdgeFrame(def)) = state.entry(*frames).map(|e| &e.def) else {
                return Err(refuse(format!("{}'s line is gone", plan.name)));
            };
            let (_, trim) = def
                .trims()
                .find(|(b, _)| *b == plan.end_b)
                .ok_or_else(|| refuse(format!("{} was not trimmed", plan.name)))?;
            trim.cut.measured()
        }
        How::Free => {
            let (ray, joint) =
                ray.ok_or_else(|| refuse(format!("{} has no axis to measure", plan.name)))?;
            let bound = match current_bounds(state, plan.component).first() {
                Some(bound) => *bound,
                None => {
                    let shift_x = joint.filter(|_| ray.shift_by_joint).and_then(|j| {
                        joint_slide_param(state, j, Motion::Tx)
                            .or_else(|| joint_slide_param(state, j, Motion::Tz))
                    });
                    let bound = add_bound(
                        state,
                        host,
                        plan.part,
                        &plan.length_name,
                        ray,
                        shift_x,
                        to,
                        BoundMode::ToFace,
                        None,
                        plan.after,
                    )?;
                    record_bound(state, plan.component, bound);
                    bound
                }
            };
            edit_bound(state, bound, |b| {
                b.to = to.clone();
                b.mode = BoundMode::ToFace;
                b.add = None;
                b.trim = Some(cut(b.trim.take()));
            })?;
            let Some(FeatureDef::BoundLength(def)) = state.entry(bound).map(|e| &e.def) else {
                return Err(refuse(format!("{}'s length is gone", plan.name)));
            };
            def.trim
                .as_ref()
                .ok_or_else(|| refuse(format!("{} was not trimmed", plan.name)))?
                .measured()
        }
    };
    let [angle, turn, low] = measured.map(|id| ValueInput::Name(state.parameters.name(id)));
    edit_part(state, plan.part, |def| {
        let slot = if plan.end_b {
            &mut def.ends.b
        } else {
            &mut def.ends.a
        };
        *slot = Some(EndCut {
            turn_angle: Some(turn),
            low: Some(low),
            ..EndCut::about(angle, None)
        });
    })?;
    // A shared miter's angle, which nothing uses now.
    if let How::Along { frames, .. } = &plan.how {
        drop_mitre_angles(state, *frames, [!plan.end_b, plan.end_b])?;
    }
    Ok(())
}

/// Lists a new bound length in its profile's record.
fn record_bound(state: &mut DocState, component: ComponentUid, bound: FeatureUid) {
    if let Some(record) = state
        .assembly
        .component_mut(component)
        .and_then(|c| c.build.as_mut())
    {
        record.bound.push(bound);
    }
}

/// The length of a member along a line runs to its edge frame's end: one
/// typed or bound elsewhere no longer.
fn run_to_end(
    state: &mut DocState,
    plan: &TrimPlan,
    frames: FeatureUid,
    host: ComponentUid,
    wanted: bool,
) -> Result<(), ModelError> {
    if !wanted {
        return Ok(());
    }
    let mount = |name: &str| GeomRef::Mount {
        feature: frames,
        name: name.to_owned(),
    };
    let to = BoundTo {
        occurrence: OccurrencePath::default(),
        geometry: mount(END),
    };
    if let Some(bound) = current_bounds(state, plan.component).first() {
        let there = matches!(state.entry(*bound).map(|e| &e.def), Some(FeatureDef::BoundLength(b))
            if b.to == to && b.mode == BoundMode::Face && b.add.is_none());
        if !there {
            edit_bound(state, *bound, |b| {
                b.to = to;
                b.mode = BoundMode::Face;
                b.add = None;
                b.trim = None;
            })?;
        }
        return Ok(());
    }
    let ray = RayPlan {
        from: JointOrigin {
            occurrence: OccurrencePath::default(),
            geometry: mount(START),
            direction: None,
            frame_override: None,
        },
        shift: [0.0; 3],
        shift_by_joint: false,
        slide_extra: 0.0,
        direction: RayDirection::default(),
        start: [0.0; 3],
        along: Z,
    };
    let bound = add_bound(
        state,
        host,
        plan.part,
        &plan.length_name,
        &ray,
        None,
        &to,
        BoundMode::Face,
        None,
        plan.after,
    )?;
    record_bound(state, plan.component, bound);
    Ok(())
}

/// Sets the trim of an edge frame's start or end, which then has no offset
/// and no joint of its own. A shared miter's angle there stays until the
/// part has its new cut (`drop_mitre_angles`).
fn set_edge_trim(
    def: &mut EdgeFrameDef<ValueInput>,
    end_b: bool,
    trim: impl FnOnce(Option<EdgeTrim<ValueInput>>) -> Option<EdgeTrim<ValueInput>>,
) {
    let (slot, offset, meets) = if end_b {
        (&mut def.end_trim, &mut def.end, &mut def.end_meets)
    } else {
        (&mut def.start_trim, &mut def.start, &mut def.start_meets)
    };
    *slot = trim(slot.take());
    *offset = None;
    *meets = None;
}

/// After the profiles are trimmed: each end is on the face or the gap off
/// it, parallel to it, its other end and every other profile where they
/// were. Anything else takes the whole command back.
fn check_trimmed<K: Kernel>(
    doc: &Document<K>,
    plans: &[TrimPlan],
    target: &TrimTarget,
    gap: f64,
    before: &[(ComponentUid, String, [V3; 2])],
) -> Result<(), ModelError> {
    let after = doc.stands();
    let far = |a: V3, b: V3| norm(sub(a, b)) > 1e-5;
    for (component, name, was) in before {
        let Some((_, _, now)) = after.iter().find(|(c, ..)| c == component) else {
            return Err(refuse(format!("{name} would be lost")));
        };
        match plans.iter().find(|p| p.component == *component) {
            Some(plan) => {
                let other = usize::from(!plan.end_b);
                if far(was[other], now[other]) {
                    return Err(refuse(format!(
                        "End {} of {name} would not stay where it is: nothing was changed",
                        letter(!plan.end_b)
                    )));
                }
            }
            None if far(was[0], now[0]) || far(was[1], now[1]) => {
                return Err(refuse(format!(
                    "{name} would change with the profiles that are trimmed: pick it too, or \
                     trim them apart"
                )));
            }
            None => {}
        }
    }
    for plan in plans {
        let on_face = || {
            let info = doc.part_info(plan.component)?;
            let length = info.length?.1;
            let (point, normal) =
                end_plane_now(doc, &info, plan.end_b, length).unwrap_or_else(|| {
                    if plan.end_b {
                        ([0.0, 0.0, length], Z)
                    } else {
                        ([0.0; 3], [0.0, 0.0, -1.0])
                    }
                });
            let world = doc.path_transform(&plan.path);
            let (point, normal) = (world.apply_point(point), world.apply_vector(normal));
            let along = dot(normal, target.plane.1);
            let off = dot(sub(target.plane.0, point), normal);
            Some(1.0 - along.abs() < 1e-9 && (off - gap).abs() < 1e-5)
        };
        if on_face() != Some(true) {
            return Err(refuse(format!(
                "End {} of {} does not come to the face: nothing was changed",
                letter(plan.end_b),
                plan.name
            )));
        }
    }
    Ok(())
}

/// Before a `build_edit` changes a trimmed end or the length it gives: the
/// end is no longer trimmed and stays as it is cut. Whether any was.
pub(crate) fn release_edited<K: Kernel>(
    doc: &mut Document<K>,
    component: ComponentUid,
    input: &EditInput,
) -> Result<bool, ModelError> {
    let Some(part) = doc.part_info(component).and_then(|i| i.part) else {
        return Ok(false);
    };
    let ends: Vec<bool> = [false, true]
        .into_iter()
        .filter(|b| is_trimmed(doc.state(), part, *b))
        .collect();
    if ends.is_empty() {
        return Ok(false);
    }
    let mut going = [
        input.ends.as_ref().is_some_and(|e| e.a.is_some()),
        input.ends.as_ref().is_some_and(|e| e.b.is_some()),
    ];
    if along_of(doc, component).is_some() {
        // An offset of the line's own; the one a trimmed end shows is 0.
        let edit = input.along.as_ref();
        for (end, offset) in [
            edit.and_then(|a| a.start.as_ref()),
            edit.and_then(|a| a.end.as_ref()),
        ]
        .into_iter()
        .enumerate()
        {
            if let Some(value) = offset
                && value_in(doc, value, Unit::MM)?.abs() > 1e-9
            {
                going[end] = true;
            }
        }
        going[1] |= input.length.is_some();
    } else if input.length.is_some()
        || input.flip.is_some()
        || input.tilt.is_some()
        || input.to.is_some()
        || input.at.as_ref().is_some_and(|a| a.point.is_some())
    {
        going = [true; 2];
    }
    let ends: Vec<bool> = ends
        .into_iter()
        .filter(|b| going[usize::from(*b)])
        .collect();
    if ends.is_empty() {
        return Ok(false);
    }
    doc.apply(|state| {
        for end_b in &ends {
            release_end(state, part, *end_b)?;
        }
        Ok(("Edit".to_owned(), ()))
    })?;
    Ok(true)
}

/// A trimmed end of the derived part `part` is no longer trimmed: it stays
/// as it is cut, its place, angle and lean values of its own. Nothing for
/// any other end. Before every change that gives an end another cut, or
/// what measured the old one would measure on for nothing.
pub(crate) fn release_end(
    state: &mut DocState,
    part: FeatureUid,
    end_b: bool,
) -> Result<(), ModelError> {
    if !is_trimmed(state, part, end_b) {
        return Ok(());
    }
    let Some(component) = state.entry(part).map(|e| e.component) else {
        return Ok(());
    };
    for frames in frames_of(state, component) {
        state.release_edge_trim(frames, end_b)?;
    }
    for bound in current_bounds(state, component) {
        let trimmed = matches!(state.entry(bound).map(|e| &e.def),
            Some(FeatureDef::BoundLength(b)) if b.trim.is_some());
        if trimmed {
            detach(state, component, bound, part)?;
        }
    }
    Ok(())
}

/// After a profile was edited: its trimmed ends keep its section and the
/// frame it is placed by as they are now.
pub(crate) fn refresh_member<K: Kernel>(
    doc: &mut Document<K>,
    component: ComponentUid,
) -> Result<(), ModelError> {
    // A section that has outgrown its cut fails the part, which then has no
    // frames: its frame is known once the section fits.
    for _ in 0..2 {
        if !refresh_once(doc, component)? {
            break;
        }
    }
    Ok(())
}

fn refresh_once<K: Kernel>(
    doc: &mut Document<K>,
    component: ComponentUid,
) -> Result<bool, ModelError> {
    let Some(info) = doc.part_info(component) else {
        return Ok(false);
    };
    let Some(part) = info.part else {
        return Ok(false);
    };
    let ends = [false, true].map(|b| is_trimmed(doc.state(), part, b));
    if ends == [false; 2] {
        return Ok(false);
    }
    let held_b = info.record.joint.is_some_and(|joint| {
        matches!(doc.feature(joint).map(|e| &e.def), Some(FeatureDef::Joint(j))
            if matches!(&j.a.geometry, GeomRef::Mount { name, .. } if name == "end_b"))
    });
    let section = uncut_box(doc, &info).as_ref().map(section_of);
    let mount = mount_at(&info, held_b);
    let keep = |m: &mut TrimMember| {
        if let Some(section) = section {
            m.section = section;
        }
        if let Some(mount) = mount {
            m.mount = mount;
        }
    };
    if !doc.state().clone().edit_trim_member(component, &keep) {
        return Ok(false);
    }
    doc.apply(|state| {
        state.edit_trim_member(component, &keep);
        Ok(("Trimmed ends kept anew".to_owned(), ()))
    })?;
    Ok(true)
}
