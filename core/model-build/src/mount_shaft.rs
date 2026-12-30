// SPDX-License-Identifier: MIT
//! A shaft mounted into a hole (mitcad#4605; `reference/linked-designs.md`, "Mount
//! Component: a shaft into a hole"): Mount Component with a round mount
//! face. The component (a rod, a pin, an axle) goes coaxially into a hole
//! of any body of the design (a profile's, a bearing's bore in an imported
//! component, a plate's), its tip into the hole from the side the hole
//! opens on.
//!
//! The shaft is the round face picked on the component (the tip the end
//! its axis points to, the other with `flip`), or its `shaft` mount frame
//! when no face is given (`docs/libraries.md`, *Mount frames*: on its axis
//! where it bears on the hole's rim, z towards its tip). The hole is its
//! round wall or its rim: a wall opens at the end past which the body has
//! no material (a blind hole's other end is closed), a hole open at both
//! ends at the end nearer the click; a rim opens where it is, into the wall
//! it bounds. A `hole` mount frame is a hole too (mitcad#6398), by its
//! joint origin or its name: it opens at the frame, its z out of it; and a
//! shaft held by its own frame goes on the hole's where a picked wall or
//! rim opens at one.
//!
//! The result is one joint in the Build host between the shaft's frame (on
//! the rim of its tip, else a fixed frame there) and the hole's (on its
//! mouth's rim, else a fixed frame there): Revolute by default (the shaft
//! turns freely about its axis), Rigid with an angle about the axis. Depth
//! 0 puts the tip flush with the mouth (with a `shaft` frame: the frame at
//! the mouth); a positive Depth goes further in, a negative one stays out.
//! Nothing is cut and the host is not changed. A diameter that does not
//! fit (a shaft larger than the hole, or smaller by more than the
//! clearance) and a shaft deeper than a blind hole are warnings in words,
//! not refusals.
//!
//! The component's Build record (role `mounted`) keeps the joint and, in
//! `mount`, the fields with `kind` `shaft`, so that `build_mounts` lists it,
//! the timeline shows it as one mount cell, Mount Component edits it (the
//! same command again on the mounted component) and the dissolve and the
//! removal of a mount (mitcad#4578) take it as any other mount. With
//! `series` it joins the operation of another mount (mitcad#7457,
//! `mount_sets.rs`), and it stays there when it is mounted again.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::geometry::{add, dot, inverse, parts, scale, sub};
use crate::place::{add_feature, refuse, value_in};
use crate::prelude::*;
use crate::{BuildRecord, BuildRole};
use mitcad_model::expr::Unit;
use mitcad_model::features::joint::MountKind;
use mitcad_model::features::{
    FeatureDef, GeomRef, JointDef, JointOrigin, OccurrencePath, ValueInput,
};
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::joints::{JointKind, SlideAxis};
use mitcad_model::kernel::Kernel;
use mitcad_model::transform::Transform;
use mitcad_model::{DocState, Document, HoleFrame, MOUNT_TOLERANCE, ModelError, ShaftHole};

use super::mount::{Mounted, component_of, free_occurrence, round_mm, series_with};

/// The record's `kind` of a shaft mount.
pub const SHAFT_KIND: &str = "shaft";

/// How much smaller than the hole a shaft may be without a warning, mm,
/// when the mount gives no clearance.
pub const SHAFT_CLEARANCE: f64 = mitcad_model::HOLE_CLEARANCE;

/// The hole a shaft goes into: its round wall or its rim picked on a body
/// of the design, or a hole's mount frame (its joint origin, or by its name
/// in `frame` instead of `geometry`, mitcad#6398), the occurrence path from
/// the Build host to its component (empty for the host's own) and the click
/// (in the Build host's coordinates), which tells the end of a hole open at
/// both ends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShaftHoleInput {
    #[serde(default)]
    pub occurrence: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub geometry: Option<GeomRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub point: Option<[f64; 3]>,
}

/// How a mounted shaft may move in its hole.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShaftJoint {
    /// Turns freely about its axis.
    #[default]
    Revolute,
    /// Fixed, at `angle` about its axis.
    Rigid,
}

impl ShaftJoint {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Revolute => "revolute",
            Self::Rigid => "rigid",
        }
    }
}

/// The fields of `build_mount_shaft` (and of `build_mount_shaft_preview`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildMountShaftInput {
    /// The component to mount, by uid or name; a component mounted as a
    /// shaft already is mounted again (its edit).
    pub component: String,
    /// The shaft's round face on the component; left out, its `shaft`
    /// mount frame (an edit keeps the face its record names).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shaft: Option<GeomRef>,
    /// The hole; an edit keeps the record's when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hole: Option<ShaftHoleInput>,
    /// How far the tip goes into the hole past its mouth, mm (negative:
    /// out of it); 0, flush, when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<ValueInput>,
    #[serde(default)]
    pub joint: ShaftJoint,
    /// A Rigid joint's turn about the axis (a number in radians, or a
    /// text with its unit).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle: Option<ValueInput>,
    /// The shaft's other end into the hole.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flip: bool,
    /// How much smaller than the hole the shaft may be without a warning,
    /// mm ([`SHAFT_CLEARANCE`] when left out).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clearance: Option<ValueInput>,
    /// Joins the mount to the operation of this mounted component
    /// (mitcad#7457), as `build_mount`'s `series`; a shaft that is in it
    /// already stays the one mount it is. Not kept in the record's `mount`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub series: Option<String>,
    /// The preview's only: where the pointer is (in the Build host's
    /// coordinates) while it is over no hole; the shaft's ghost stands
    /// there with its tip, turned as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub point: Option<[f64; 3]>,
}

/// A shaft mount planned against the document as it is.
#[derive(Debug, Clone)]
pub struct ShaftPlan {
    pub component: ComponentUid,
    pub name: String,
    /// The component's occurrence in the Build host the mount places (None:
    /// a new one).
    pub occurrence: Option<OccurrenceUid>,
    /// The joint, its side `a` without the component's occurrence (added
    /// when it is made) and the occurrences from the component down to the
    /// shaft's.
    pub joint: Option<JointDef<ValueInput>>,
    pub a_path: Vec<OccurrenceUid>,
    /// Where the component's occurrence goes, in the Build host.
    pub placement: Transform,
    pub shaft_diameter: Option<f64>,
    pub hole_diameter: Option<f64>,
    pub hole_length: Option<f64>,
    pub blind: bool,
    pub depth: f64,
    /// The mouth and the way into the hole, in the Build host.
    pub mouth: Option<[f64; 3]>,
    pub inward: Option<[f64; 3]>,
    pub warnings: Vec<String>,
    /// What the record keeps (`mount`).
    pub record: Value,
}

/// Whether a Build record is a shaft mount's (mitcad#4605).
pub fn is_shaft_mount(record: &BuildRecord) -> bool {
    record.role == BuildRole::Mounted
        && record
            .mount
            .as_ref()
            .and_then(|m| m.get("kind"))
            .and_then(Value::as_str)
            == Some(SHAFT_KIND)
}

/// The record's fields as `build_mount_shaft`'s, for `component`.
fn record_input(
    record: &BuildRecord,
    component: ComponentUid,
) -> Result<BuildMountShaftInput, ModelError> {
    let mut fields = record.mount.clone().unwrap_or_else(|| json!({}));
    if let Some(o) = fields.as_object_mut() {
        o.remove("kind");
        o.insert("component".to_owned(), json!(component.to_string()));
    }
    serde_json::from_value(fields).map_err(|e| refuse(format!("the mount's fields: {e}")))
}

/// A number for a message: to a hundredth of a millimetre.
fn mm(v: f64) -> String {
    format!("{}", (v * 100.0).round() / 100.0)
}

/// The sign of a joint frame's z against a direction.
fn sign_along(frame: &Transform, direction: [f64; 3]) -> f64 {
    if dot(parts(frame)[3], direction) < 0.0 {
        -1.0
    } else {
        1.0
    }
}

/// A shaft mount (mitcad#4605).
pub trait MountShaftBuild<K: Kernel> {
    /// Plans a shaft mount without making it.
    fn plan_mount_shaft(&self, input: &BuildMountShaftInput) -> Result<ShaftPlan, ModelError>;

    /// Mounts a component as a shaft into a hole (see the module
    /// documentation); one undo step `Mount <name>`, or `Edit <name>` for a
    /// component mounted as a shaft already, whose record gives the shaft
    /// and the hole left out.
    fn build_mount_shaft(&mut self, input: &BuildMountShaftInput) -> Result<Mounted, ModelError>;

    /// A shaft mount mounted again with the fields `change` (as
    /// `build_mount_shaft`'s) over its record's; `label` the undo step's.
    fn build_mount_shaft_again(
        &mut self,
        component: ComponentUid,
        change: &Value,
        label: Option<String>,
    ) -> Result<Mounted, ModelError>;
}

impl<K: Kernel> MountShaftBuild<K> for Document<K> {
    fn plan_mount_shaft(&self, input: &BuildMountShaftInput) -> Result<ShaftPlan, ModelError> {
        let component = component_of(self, &input.component)?;
        let record = self
            .assembly()
            .component(component)
            .and_then(|c| c.build.clone());
        // A shaft mounted already: its record gives what is left out, and
        // its occurrence is the one placed.
        let (input, occurrence) = match &record {
            Some(r) if is_shaft_mount(r) => {
                let kept = record_input(r, component)?;
                let mut given = input.clone();
                if given.shaft.is_none() {
                    given.shaft = kept.shaft;
                }
                if given.hole.is_none() {
                    given.hole = kept.hole;
                }
                let occurrence = self
                    .placed_in_host(component)
                    .and_then(|p| p.first().copied());
                (given, occurrence)
            }
            _ => (input.clone(), None),
        };
        plan_shaft(self, &input, component, occurrence, record.as_ref())
    }

    fn build_mount_shaft(&mut self, input: &BuildMountShaftInput) -> Result<Mounted, ModelError> {
        if input.point.is_some() {
            return Err(refuse(
                "point is for the preview only: give the hole the shaft goes into",
            ));
        }
        let series = input
            .series
            .as_deref()
            .map(|with| series_with(self, with))
            .transpose()?;
        let plan = self.plan_mount_shaft(input)?;
        let edit = self
            .assembly()
            .component(plan.component)
            .and_then(|c| c.build.as_ref())
            .is_some_and(is_shaft_mount);
        let label = if edit {
            format!("Edit {}", plan.name)
        } else {
            format!("Mount {}", plan.name)
        };
        apply_shaft(self, &plan, label, series)
    }

    fn build_mount_shaft_again(
        &mut self,
        component: ComponentUid,
        change: &Value,
        label: Option<String>,
    ) -> Result<Mounted, ModelError> {
        let record = self
            .assembly()
            .component(component)
            .and_then(|c| c.build.clone())
            .filter(is_shaft_mount)
            .ok_or_else(|| {
                refuse(format!(
                    "{} is not mounted as a shaft",
                    self.assembly().name(component)
                ))
            })?;
        let mut fields = record.mount.clone().unwrap_or_else(|| json!({}));
        if let (Some(into), Some(over)) = (fields.as_object_mut(), change.as_object()) {
            for (key, value) in over {
                if value.is_null() {
                    into.remove(key);
                } else {
                    into.insert(key.clone(), value.clone());
                }
            }
            into.remove("kind");
        }
        fields["component"] = json!(component.to_string());
        let input: BuildMountShaftInput = serde_json::from_value(fields).map_err(|e| {
            refuse(format!(
                "a shaft mount is changed by its shaft, hole, depth, joint, angle, flip and \
                 clearance: {e}"
            ))
        })?;
        let series = input
            .series
            .as_deref()
            .map(|with| series_with(self, with))
            .transpose()?;
        let occurrence = self
            .placed_in_host(component)
            .and_then(|p| p.first().copied());
        let plan = plan_shaft(self, &input, component, occurrence, Some(&record))?;
        let label = label.unwrap_or_else(|| format!("Edit {}", plan.name));
        apply_shaft(self, &plan, label, series)
    }
}

/// The plan made, and joined to the operation of the mounted component
/// `series`, as one undo step.
fn apply_shaft<K: Kernel>(
    doc: &mut Document<K>,
    plan: &ShaftPlan,
    label: String,
    series: Option<ComponentUid>,
) -> Result<Mounted, ModelError> {
    if plan.joint.is_none() {
        return Err(refuse("click the hole the shaft goes into"));
    }
    let active = doc.build_host();
    doc.state().editable(active)?;
    doc.apply(|state| {
        let made = make_shaft(state, plan, active)?;
        if let Some(with) = series {
            crate::mount_sets::join_alone(&mut state.assembly, made.component, with);
        }
        Ok((label, made))
    })
}

/// Where a shaft goes in: the joint's side on the hole (the rim at its
/// mouth, else a fixed frame there; a mount frame's joint origin), the
/// mouth and the way in, in the hole's component's coordinates, and what is
/// known of the hole.
struct HoleEnd {
    geometry: GeomRef,
    mouth: [f64; 3],
    inward: [f64; 3],
    diameter: Option<f64>,
    length: f64,
    blind: bool,
}

impl HoleEnd {
    fn of_hole(hole: ShaftHole) -> Self {
        let geometry = match hole.rim {
            Some(edge) => GeomRef::Edge {
                body: hole.body,
                edge,
            },
            None => GeomRef::FixedPlane {
                origin: hole.mouth,
                normal: hole.inward,
                x_axis: None,
            },
        };
        Self {
            geometry,
            mouth: hole.mouth,
            inward: hole.inward,
            diameter: Some(hole.diameter),
            length: hole.length,
            blind: hole.blind,
        }
    }

    /// A hole's mount frame (mitcad#6398): its z out of the hole's face, so
    /// the shaft goes in against it; the hole's depth is not told.
    fn of_frame(frame: &HoleFrame) -> Self {
        let [origin, _, _, z] = parts(&frame.at);
        Self {
            geometry: GeomRef::Datum(frame.feature),
            mouth: origin,
            inward: scale(z, -1.0),
            diameter: frame.diameter,
            length: 0.0,
            blind: false,
        }
    }
}

/// The hole's geometry a mount names: the pick, or the joint origin of the
/// mount frame `frame` names in the component `path` ends in (or in one
/// placed in it, mitcad#6398).
fn hole_pick<K: Kernel>(
    doc: &Document<K>,
    at: &ShaftHoleInput,
    path: &[OccurrenceUid],
) -> Result<GeomRef, ModelError> {
    match (&at.geometry, &at.frame) {
        (Some(geometry), None) => Ok(geometry.clone()),
        (None, Some(name)) => {
            let a = doc.assembly();
            let component =
                mitcad_model::internal::joints::path_component(a, doc.build_host(), path)
                    .map_err(refuse)?;
            doc.frames_under(component)
                .iter()
                .find(|f| f.frame.spec.name == *name)
                .map(|f| GeomRef::Datum(f.frame.feature))
                .ok_or_else(|| refuse(format!("{} has no mount frame {name}", a.name(component))))
        }
        _ => Err(refuse(
            "the hole is picked geometry or a mount frame named by `frame`: give one of them",
        )),
    }
}

/// Plans a shaft mount of `component`; `occurrence` its occurrence in the
/// Build host when it is mounted already, `record` its Build record.
fn plan_shaft<K: Kernel>(
    doc: &Document<K>,
    input: &BuildMountShaftInput,
    component: ComponentUid,
    occurrence: Option<OccurrenceUid>,
    record: Option<&BuildRecord>,
) -> Result<ShaftPlan, ModelError> {
    let a = doc.assembly();
    let name = a.name(component);
    doc.mount_solid_check(component)?;
    let host = doc.build_host();
    if component == host || a.contains(component, host) {
        return Err(refuse(format!(
            "{name} holds the component the Build parts go in: mount another component"
        )));
    }
    if record.is_some_and(|r| !is_shaft_mount(r)) {
        return Err(refuse(format!(
            "{name} is a Build part or mounted on a profile already: mount another component, or \
             remove its mount first"
        )));
    }
    // The occurrence it places: the mounted one, else one in the Build
    // host that no joint places, else a new one.
    let occurrence = match occurrence {
        Some(o) => Some(o),
        None => free_occurrence(doc, component, host)?,
    };
    // The shaft: its frame in the component's coordinates, where the
    // occurrence's own joints have it when it is flexible (mitcad#7891),
    // its joint side and the sign of that frame's z against the way it
    // goes in.
    let mut r = doc.resolver();
    let (a_geometry, a_path, frame_a, s_a, shaft_diameter) = match &input.shaft {
        Some(pick) => {
            let shaft = doc.mount_shaft(component, pick, input.flip)?;
            let owner = doc
                .body_component(shaft.body)
                .ok_or_else(|| refuse("the shaft's body has no component"))?;
            let path = doc
                .occurrences_down(component, owner)
                .ok_or_else(|| refuse("the shaft's body is not in the component"))?;
            let geometry = match &shaft.rim {
                Some(rim) => GeomRef::Edge {
                    body: shaft.body,
                    edge: rim.clone(),
                },
                None => GeomRef::FixedPlane {
                    origin: shaft.tip,
                    normal: shaft.direction,
                    x_axis: None,
                },
            };
            let local =
                mitcad_model::internal::joints::origin_frame(&mut r, &geometry).map_err(refuse)?;
            let s = sign_along(&local, shaft.direction);
            let frame = doc
                .path_transform_in(occurrence.as_slice(), &path)
                .after(&local);
            (geometry, path, frame, s, Some(shaft.diameter))
        }
        None => {
            if input.flip {
                return Err(refuse(
                    "a shaft held by its shaft frame goes in tip first: Flip is for a round face \
                     picked",
                ));
            }
            let frame = doc
                .frames_in(occurrence.as_slice(), component)
                .into_iter()
                .find(|f| f.frame.spec.kind == MountKind::Shaft)
                .ok_or_else(|| {
                    refuse(format!(
                        "click the round face of {name} that goes into the hole: it has no shaft \
                         frame"
                    ))
                })?;
            (
                GeomRef::Datum(frame.frame.feature),
                frame.frame.path.clone(),
                frame.at,
                1.0,
                frame.frame.spec.diameter_mm(),
            )
        }
    };
    let depth = match &input.depth {
        Some(v) => value_in(doc, v, Unit::MM)?,
        None => 0.0,
    };
    let angle = match (&input.angle, input.joint) {
        (Some(v), ShaftJoint::Rigid) => value_in(doc, v, Unit::DEG)?,
        _ => 0.0,
    };
    let clearance = match &input.clearance {
        Some(v) => value_in(doc, v, Unit::MM)?,
        None => SHAFT_CLEARANCE,
    };
    if clearance < 0.0 {
        return Err(refuse("the clearance is 0 or more"));
    }
    let mut record_fields = serde_json::to_value(input).map_err(|e| refuse(e.to_string()))?;
    if let Some(o) = record_fields.as_object_mut() {
        o.remove("component");
        o.remove("point");
        o.remove("series");
        o.insert("kind".to_owned(), json!(SHAFT_KIND));
    }
    let mut plan = ShaftPlan {
        component,
        name: name.clone(),
        occurrence,
        joint: None,
        a_path: a_path.clone(),
        placement: Transform::IDENTITY,
        shaft_diameter,
        hole_diameter: None,
        hole_length: None,
        blind: false,
        depth,
        mouth: None,
        inward: None,
        warnings: Vec::new(),
        record: record_fields,
    };
    // Where the component is drawn now in the Build host, as its joints
    // and moves place it (the pointer's ghost keeps its turn).
    let now = occurrence
        .and_then(|o| {
            let mut path =
                mitcad_model::internal::links::first_path(doc.assembly(), host, None).ok()?;
            path.push(o);
            Some(inverse(&doc.host_placement()).after(&doc.path_transform(&path)))
        })
        .unwrap_or(Transform::IDENTITY);
    let Some(hole_at) = &input.hole else {
        // The preview's ghost at the pointer: the tip there.
        if let Some(point) = input.point {
            let tip = now.after(&frame_a);
            let shift = sub(point, parts(&tip)[0]);
            plan.placement = Transform::translation(shift).after(&now);
        } else {
            plan.placement = now;
        }
        return Ok(plan);
    };
    // The hole: on any body of the design but the shaft's component's, or a
    // hole's mount frame (mitcad#6398).
    let mut b_path = doc.path_from_host(&hole_at.occurrence)?;
    let picked = hole_pick(doc, hole_at, &b_path)?;
    // A frame given by its name is kept as its joint origin.
    if let Some(kept) = plan.record.get_mut("hole").and_then(Value::as_object_mut) {
        kept.remove("frame");
        kept.insert("geometry".to_owned(), json!(picked));
    }
    let framed = doc.hole_frame(&picked);
    let owner = match (&picked, &framed) {
        (_, Some(frame)) => frame.component,
        (GeomRef::Face { body, .. } | GeomRef::Edge { body, .. }, None) => doc
            .body_component(*body)
            .ok_or_else(|| refuse("the pick is on no body of the design"))?,
        _ => {
            return Err(refuse(
                "a shaft goes into a hole: click the hole's round face or its rim",
            ));
        }
    };
    if doc.components_below(component).contains(&owner) {
        return Err(refuse(format!(
            "the hole is in {name} itself: click a hole of another component"
        )));
    }
    let at_path = mitcad_model::internal::joints::path_component(doc.assembly(), host, &b_path)
        .map_err(refuse)?;
    if at_path != owner {
        let below = doc
            .occurrences_down(at_path, owner)
            .ok_or_else(|| refuse("the hole is not on the occurrence picked"))?;
        b_path.extend(below);
    }
    let b_place = doc.path_transform(&b_path);
    let near = hole_at.point.map(|p| inverse(&b_place).apply_point(p));
    let hole = match &framed {
        Some(frame) => HoleEnd::of_frame(frame),
        None => {
            let mut hole = HoleEnd::of_hole(doc.shaft_hole(&picked, near)?);
            // A shaft held by its frame goes on the hole's own frame where
            // it opens, when it has one (mitcad#6398).
            if input.shaft.is_none()
                && let Some(frame) = doc.hole_frame_at(owner, hole.mouth, scale(hole.inward, -1.0))
            {
                let on = HoleEnd::of_frame(&frame);
                hole.geometry = on.geometry;
                hole.mouth = on.mouth;
                hole.inward = on.inward;
            }
            hole
        }
    };
    // The policies: the joint references both components.
    for (c, what) in [(component, "the shaft"), (owner, "the hole")] {
        let policy = doc.assembly().policy(c);
        if !policy.references_from_others {
            return Err(refuse(format!(
                "{}'s design policy keeps other components from referencing it: {what} cannot \
                 be joined; allow references from others",
                doc.assembly().name(c)
            )));
        }
    }
    let b_geometry = hole.geometry.clone();
    let local_b =
        mitcad_model::internal::joints::origin_frame(&mut r, &b_geometry).map_err(refuse)?;
    let s_b = sign_along(&local_b, hole.inward);
    let frame_b = b_place.after(&local_b);
    // frame_a = frame_b · Rz(angle) · T(0, 0, offset) · flip: the tip on the
    // mouth's axis, `depth` further in, its way in along the hole's.
    let flip = s_a * s_b < 0.0;
    let offset = s_b * depth;
    let turn = s_b * angle;
    let at_a = frame_b.after(&mitcad_model::internal::joints::shifted_alignment(
        turn,
        [0.0, 0.0, offset],
        flip,
    ));
    plan.placement = at_a.after(&inverse(&frame_a));
    let offset_value = match &input.depth {
        _ if depth.abs() <= 1e-9 => None,
        Some(ValueInput::Name(text)) if s_b > 0.0 => Some(ValueInput::Name(text.clone())),
        Some(ValueInput::Name(text)) => Some(ValueInput::Name(format!("-({text})"))),
        _ => Some(ValueInput::Number(round_mm(offset))),
    };
    plan.joint = Some(JointDef {
        kind: match input.joint {
            ShaftJoint::Revolute => JointKind::Revolute,
            ShaftJoint::Rigid => JointKind::Rigid,
        },
        slide_axis: SlideAxis::Z,
        a: JointOrigin {
            occurrence: OccurrencePath(Vec::new()),
            geometry: a_geometry,
            direction: None,
            frame_override: None,
        },
        b: JointOrigin {
            occurrence: OccurrencePath(b_path),
            geometry: b_geometry,
            direction: None,
            frame_override: None,
        },
        x_offset: None,
        y_offset: None,
        offset: offset_value,
        angle: (turn.abs() > 1e-9).then_some(ValueInput::Number(turn)),
        flip,
        limits: BTreeMap::new(),
        position: BTreeMap::new(),
        start: BTreeMap::new(),
        offset_from: Default::default(),
        gap: None,
        place: None,
        aim: None,
    });
    let host_of = |p: [f64; 3]| b_place.apply_point(p);
    plan.mouth = Some(host_of(hole.mouth));
    plan.inward = Some(sub(
        host_of(add(hole.mouth, hole.inward)),
        host_of(hole.mouth),
    ));
    plan.hole_diameter = hole.diameter;
    plan.hole_length = (hole.length > 0.0).then_some(hole.length);
    plan.blind = hole.blind;
    // The fit, in words: warnings, not refusals. A hole's mount frame that
    // gives no diameter has none to compare.
    if let (Some(shaft), Some(bore)) = (shaft_diameter, hole.diameter) {
        if shaft > bore + MOUNT_TOLERANCE {
            plan.warnings.push(format!(
                "The shaft (Ø{} mm) is larger than the hole (Ø{} mm): it does not fit.",
                mm(shaft),
                mm(bore)
            ));
        } else if bore - shaft > clearance + MOUNT_TOLERANCE {
            plan.warnings.push(format!(
                "The shaft (Ø{} mm) is {} mm smaller than the hole (Ø{} mm), more than the \
                 clearance of {} mm.",
                mm(shaft),
                mm(bore - shaft),
                mm(bore),
                mm(clearance)
            ));
        }
    }
    if hole.blind && hole.length > 0.0 && depth > hole.length + MOUNT_TOLERANCE {
        plan.warnings.push(format!(
            "The shaft goes {} mm deeper than the hole, which is {} mm deep.",
            mm(depth - hole.length),
            mm(hole.length)
        ));
    }
    Ok(plan)
}

/// Makes a planned shaft mount: the occurrence placed, the joint (the old
/// one edited when the component is mounted again), the record.
fn make_shaft(
    state: &mut DocState,
    plan: &ShaftPlan,
    active: ComponentUid,
) -> Result<Mounted, ModelError> {
    let component = plan.component;
    let joint_def = plan
        .joint
        .clone()
        .ok_or_else(|| refuse("click the hole the shaft goes into"))?;
    let old = state
        .assembly
        .component(component)
        .and_then(|c| c.build.clone())
        .filter(is_shaft_mount);
    let occurrence = match plan.occurrence {
        Some(o) => o,
        None => state.assembly.place(component, active, plan.placement),
    };
    if let Some(o) = state.assembly.occurrence_mut(occurrence) {
        o.transform = plan.placement;
        o.grounded = false;
    }
    let mut joint_def = joint_def;
    let mut a_path = vec![occurrence];
    a_path.extend(plan.a_path.iter().copied());
    joint_def.a.occurrence = OccurrencePath(a_path);
    let joint = match old.as_ref().and_then(|r| r.joint) {
        Some(j) if state.position(j).is_some() => {
            state.edit_feature(j, &FeatureDef::Joint(joint_def))?;
            j
        }
        _ => add_feature(state, FeatureDef::Joint(joint_def), active)?,
    };
    let record = BuildRecord {
        role: BuildRole::Mounted,
        joint: Some(joint),
        mount: Some(plan.record.clone()),
        copied: old.as_ref().is_some_and(|r| r.copied),
        // The series it is in (mitcad#7457, `mount_sets.rs`).
        spacing: old.as_ref().and_then(|r| r.spacing.clone()),
        ..BuildRecord::default()
    };
    if let Some(c) = state.assembly.component_mut(component) {
        c.build = Some(record);
    }
    Ok(Mounted {
        component,
        occurrence: Some(occurrence),
        joint: Some(joint),
        warnings: plan.warnings.clone(),
        ..Mounted::default()
    })
}

/// Where a shaft plan moves its component from where the design draws it
/// now (the preview's ghost): the rigid move in the design's coordinates
/// and the occurrence's path from the root; None when the mount makes a
/// new occurrence.
pub fn shaft_plan_move<K: Kernel>(
    doc: &Document<K>,
    plan: &ShaftPlan,
) -> Option<(Transform, OccurrencePath)> {
    let occurrence = plan.occurrence?;
    let a = doc.assembly();
    if a.occurrence(occurrence)?.parent != doc.build_host() {
        return None;
    }
    let mut path = mitcad_model::internal::links::first_path(a, doc.build_host(), None).ok()?;
    path.push(occurrence);
    let now = doc.path_transform(&path);
    let moved = doc
        .host_placement()
        .after(&plan.placement)
        .after(&inverse(&now));
    Some((moved, OccurrencePath(path)))
}

/// The JSON of a shaft plan (`build_mount_shaft_preview`), in the design's
/// coordinates.
pub fn shaft_plan_json(plan: &ShaftPlan, host: &Transform) -> Value {
    let point = |p: Option<[f64; 3]>| p.map(|p| host.apply_point(p));
    let way = |v: Option<[f64; 3]>| v.map(|v| sub(host.apply_point(v), host.apply_point([0.0; 3])));
    let [o, x, y, z] = parts(&host.after(&plan.placement));
    json!({
        "component": plan.component,
        "name": plan.name,
        "kind": SHAFT_KIND,
        "placed": plan.joint.is_some(),
        "placement": {"origin": o, "x": x, "y": y, "z": z},
        "shaft_diameter": plan.shaft_diameter,
        "hole_diameter": plan.hole_diameter,
        "hole_length": plan.hole_length,
        "blind": plan.blind,
        "depth": plan.depth,
        "mouth": point(plan.mouth),
        "inward": way(plan.inward),
        "joint": plan.joint.as_ref().map(|j| j.kind.as_str()),
        "warnings": plan.warnings,
    })
}
