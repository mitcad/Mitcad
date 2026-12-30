// SPDX-License-Identifier: MIT
//! Commands and queries of joints (mitcad#55, see `reference/assemblies.md`, "Joints").

use mitcad_model_commands::prelude::*;
use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::dispatch::named_enum;
use super::prelude::*;
use super::{ApiError, add_feature_notices};
use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::assembly::matrix_rows;
use mitcad_model::constraints::{RowReference, RowTypeCheck};
use mitcad_model::datum::Vec3;
use mitcad_model::features::{
    AsBuiltJointDef, ConstraintRow, ConstraintSetDef, ConstraintType, Coupling, FeatureDef,
    FrameOverride, GeomRef, JointDef, JointOrigin, JointPosition, Limits, LinkedMotion,
    MotionLinkDef, OccurrencePath, OffsetFrom, OffsetReference, OriginDirection, RigidGroupDef,
    ValueInput,
};
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::internal::document::status_text;
use mitcad_model::internal::joints::{find_path_from, frame_parts, limit_values, path_component};
use mitcad_model::joints::{
    DofUnit, DragTarget, Dragged, JointKind, JointResult, Motion, SlideAxis, joint_holder,
    rigid_group_members,
};
use mitcad_model::kernel::Kernel;
use mitcad_model::thread_seat::ThreadSeat;
use mitcad_model::transform::Transform;

/// The `joint_dof` query's refusals (mitcad#7018).
const DOF_NOT_PLACED: &str = "the component is not placed at this point of the timeline: \
                              the pattern that places it comes later or has no result";
const DOF_NOT_ANALYZED: &str = "the joints of the assembly could not be analyzed, so the \
                                component's degrees of freedom are not known";

/// A joint origin in a command: the occurrence by a path from the joint's
/// component (uids or names; empty: the component's own geometry).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct OriginInput {
    #[serde(default)]
    occurrence: String,
    geometry: GeomRef,
    /// The z axis of an origin on a point along geometry of the same
    /// component (mitcad#3185); a joint's origin only.
    #[serde(default)]
    direction: Option<OriginDirection>,
    #[serde(default)]
    frame_override: Option<FrameOverride>,
}

impl OriginInput {
    /// The reference as the model checks a constraint row's
    /// ([`Document::constraint_row`]).
    fn row_reference(&self) -> RowReference<'_> {
        RowReference {
            occurrence: &self.occurrence,
            geometry: &self.geometry,
            frame_override: self.frame_override,
        }
    }
}

/// The fields of `add_joint`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AddJoint {
    kind: JointKind,
    #[serde(default)]
    slide_axis: SlideAxis,
    a: OriginInput,
    b: OriginInput,
    /// X Offset and Y Offset (mitcad#4298).
    #[serde(default)]
    x_offset: Option<ValueInput>,
    #[serde(default)]
    y_offset: Option<ValueInput>,
    #[serde(default)]
    offset: Option<ValueInput>,
    #[serde(default)]
    angle: Option<ValueInput>,
    #[serde(default)]
    flip: bool,
    #[serde(default)]
    limits: Limits<ValueInput>,
    #[serde(default)]
    position: JointPosition<ValueInput>,
    #[serde(default)]
    start: BTreeMap<Motion, f64>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    component: Option<String>,
    /// Without a `name`: named after its kind (`Revolute1`, mitcad#5485).
    #[serde(default)]
    name_by_kind: bool,
    /// What the offsets are measured from (mitcad#5789).
    #[serde(default)]
    offset_from: OffsetFromInput,
    /// How far the shoulder stays off the rim of two threaded ends
    /// (mitcad#6756); their default without it.
    #[serde(default)]
    gap: Option<ValueInput>,
}

/// An offset's references in a command or query (mitcad#5789): one on
/// each side, by paths from the joint's component.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct OffsetPairInput {
    a: OriginInput,
    b: OriginInput,
}

/// `offset_from` of `add_joint`: the references of X Offset, Y Offset and
/// Z Offset (`offset`), each optional.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct OffsetFromInput {
    #[serde(default)]
    x_offset: Option<OffsetPairInput>,
    #[serde(default)]
    y_offset: Option<OffsetPairInput>,
    #[serde(default)]
    offset: Option<OffsetPairInput>,
}

/// The `joint_offset_snaps` query (mitcad#5789): where a drag of one
/// offset of a joint being made or edited snaps flush.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct JointOffsetSnapsQuery {
    a: OriginInput,
    b: OriginInput,
    /// `x_offset`, `y_offset` or `offset`.
    field: String,
    /// The joint's Angle, radians.
    #[serde(default)]
    angle: f64,
    #[serde(default)]
    flip: bool,
    /// The offset's reference now, if it has one.
    #[serde(default)]
    from: Option<OffsetPairInput>,
    /// The component the paths start in (the active one when left out).
    #[serde(default)]
    component: Option<String>,
    /// The joint's Gap, mm, when it has its own (mitcad#6756).
    #[serde(default)]
    gap: Option<f64>,
}

/// The `joint_gap` query (mitcad#6756): whether a joint being made or
/// edited is between two threaded ends, and where it then stands.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct JointGapQuery {
    a: OriginInput,
    b: OriginInput,
    #[serde(default)]
    flip: bool,
    /// The joint's Gap, mm; the ends' default without.
    #[serde(default)]
    gap: Option<f64>,
    /// The component the paths start in (the active one when left out).
    #[serde(default)]
    component: Option<String>,
}

/// The fields of `add_as_built_joint`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AddAsBuiltJoint {
    kind: JointKind,
    #[serde(default)]
    slide_axis: SlideAxis,
    a: String,
    b: String,
    #[serde(default)]
    origin: Option<OriginInput>,
    #[serde(default)]
    limits: Limits<ValueInput>,
    #[serde(default)]
    position: JointPosition<ValueInput>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    component: Option<String>,
    /// A slider's line (mitcad#3856): a straight edge, a sketch line or an
    /// axis by a path from the joint's component, the other way with
    /// `slide_reverse`.
    #[serde(default)]
    slide_direction: Option<OriginInput>,
    #[serde(default)]
    slide_reverse: bool,
}

named_enum! {
    /// The variants are the commands' names (`add_joint`, ...).
    #[allow(clippy::enum_variant_names)]
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum JointCommand {
        "add_joint" => AddJoint(Box<AddJoint>),
        "add_as_built_joint" => AddAsBuiltJoint(Box<AddAsBuiltJoint>),
        "add_rigid_group" => AddRigidGroup {
            occurrences: Vec<String>,
            #[serde(default)]
            name: Option<String>,
            #[serde(default)]
            component: Option<String>,
        },
        /// Drives free motions: a value each, null to take it away.
        "drive_joint" => DriveJoint {
            joint: String,
            values: BTreeMap<Motion, Option<ValueInput>>,
            /// A flexible occurrence (mitcad#1793): the joint of its component
            /// driven for it alone.
            #[serde(default)]
            occurrence: Option<String>,
        },
        "drag_occurrence" => DragOccurrence {
            occurrence: String,
            #[serde(default)]
            point: Option<Vec3>,
            /// Where the contact sets are checked from (mitcad#3048): the
            /// last preview's `reached`.
            #[serde(default)]
            from: Option<Vec3>,
            /// A point to pull toward, or else `ray` (mitcad#4053).
            #[serde(default)]
            target: Option<Vec3>,
            #[serde(default)]
            ray: Option<RayInput>,
        },
        /// A constraint set (mitcad#148): rows of `constraint_set`, their
        /// occurrences also by names.
        "add_constraint_set" => AddConstraintSet {
            rows: Vec<Value>,
            #[serde(default)]
            name: Option<String>,
            #[serde(default)]
            component: Option<String>,
        },
        /// A motion link (mitcad#466): joints by uid or name, occurrences of
        /// picked geometry also by names.
        "add_motion_link" => AddMotionLink(Box<AddMotionLink>),
    }
}

/// A joint's motion in `add_motion_link`: the joint by uid or name.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MotionInput {
    joint: String,
    motion: Motion,
    /// A joint of a flexible occurrence's component (mitcad#1793): that
    /// occurrence, placed in the link's component (uid or name).
    #[serde(default)]
    occurrence: Option<String>,
}

/// The fields of `add_motion_link`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AddMotionLink {
    a: MotionInput,
    b: MotionInput,
    coupling: Value,
    #[serde(default)]
    reverse: bool,
    #[serde(default)]
    offset: Option<ValueInput>,
    /// Without an offset: keep the joints where they are (the default for
    /// every coupling but a cam).
    #[serde(default)]
    as_built: Option<bool>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    component: Option<String>,
    /// Without a `name`: named after its coupling (`RackPinion1`,
    /// mitcad#5485).
    #[serde(default)]
    name_by_kind: bool,
}

/// The `motion_link_offset` query (mitcad#466): the offset that keeps a
/// link's joints where they are at the marker, for a panel to add the link
/// as the `add_motion_link` command would.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MotionLinkOffsetQuery {
    a: MotionInput,
    b: MotionInput,
    coupling: Value,
    #[serde(default)]
    reverse: bool,
    #[serde(default)]
    component: Option<String>,
}

/// The `joints` query's `dof` when left out.
pub(crate) fn with_dof() -> bool {
    true
}

/// The `joint_dof` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct JointDofQuery {
    occurrence: String,
}

/// The `joint_drag` query: where `drag_occurrence` would put the
/// occurrences.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct JointDragQuery {
    occurrence: String,
    #[serde(default)]
    point: Option<Vec3>,
    /// Where the contact sets are checked from (mitcad#3048): the previous
    /// answer's `reached` of the same drag.
    #[serde(default)]
    from: Option<Vec3>,
    /// A point to pull toward, or else `ray` (mitcad#4053).
    #[serde(default)]
    target: Option<Vec3>,
    #[serde(default)]
    ray: Option<RayInput>,
}

/// The pointer's ray of a drag (mitcad#4053), in the dragged occurrence's
/// parent's coordinates: the grabbed point goes where the joints let it lie
/// nearest it.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RayInput {
    origin: Vec3,
    direction: Vec3,
}

/// What a drag pulls toward: a `target` point or a `ray`, one of them.
fn drag_target(target: Option<Vec3>, ray: Option<RayInput>) -> Result<DragTarget, ApiError> {
    match (target, ray) {
        (Some(target), None) => Ok(DragTarget::Point(target)),
        (None, Some(RayInput { origin, direction })) => Ok(DragTarget::Ray { origin, direction }),
        (Some(_), Some(_)) => Err(ApiError("give target or ray, not both".to_owned())),
        (None, None) => Err(ApiError("give target or ray".to_owned())),
    }
}

/// The `joint_poses` query (mitcad#1701): where a joint's motion driven to
/// each value in turn puts the occurrences, without a recompute.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct JointPosesQuery {
    joint: String,
    motion: Motion,
    /// mm for a slide, radians for a turn.
    values: Vec<f64>,
    /// A flexible occurrence (mitcad#1805): the joint as it moves inside it,
    /// for it alone.
    #[serde(default)]
    occurrence: Option<String>,
}

/// The `joint_holder` query (mitcad#1856): the lowest component that holds
/// a joint's picks, and where a component (the active one) stands to it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct JointHolderQuery {
    /// Each pick's occurrence path from the root (uids or names; empty:
    /// the root's own geometry).
    occurrences: Vec<String>,
    /// The component compared with the holder (the active one when left
    /// out).
    #[serde(default)]
    component: Option<String>,
}

/// The `joint_frame` query: the frame a joint origin gives at the marker,
/// for a panel to show where an origin snaps before the joint exists.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct JointFrameQuery {
    /// The path from `component` (uids or names; empty: its own geometry).
    #[serde(default)]
    occurrence: String,
    geometry: GeomRef,
    /// An origin on a point aimed along geometry of the same component
    /// (mitcad#3185).
    #[serde(default)]
    direction: Option<Box<OriginDirection>>,
    #[serde(default)]
    frame_override: Option<FrameOverride>,
    /// The component the path starts in (the root when left out), whose
    /// coordinates the frame is in.
    #[serde(default)]
    component: Option<String>,
}

/// The `constraint_row` query (mitcad#148): a row's references before the
/// row is added.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ConstraintRowQuery {
    a: OriginInput,
    b: OriginInput,
    #[serde(default)]
    a2: Option<OriginInput>,
    #[serde(default)]
    b2: Option<OriginInput>,
    /// A type to check the references against.
    #[serde(default, rename = "type")]
    kind: Option<ConstraintType>,
    /// A center's check holds the sides parallel (mitcad#3495).
    #[serde(default)]
    parallel: bool,
    /// The component the paths start in (the active one when left out).
    #[serde(default)]
    component: Option<String>,
}

fn frame_json(frame: &Transform) -> Value {
    let [origin, x_axis, y_axis, z_axis] = frame_parts(frame);
    json!({"origin": origin, "x_axis": x_axis, "y_axis": y_axis, "z_axis": z_axis})
}

/// A joint's frames where it is, as the `joints` query gives them.
pub(crate) fn frames_json(joint: &JointResult) -> Value {
    json!({"a": frame_json(&joint.frame_a), "b": frame_json(&joint.frame_b)})
}

fn motions_json(motions: &[Motion]) -> Value {
    json!(motions.iter().map(|m| m.as_str()).collect::<Vec<_>>())
}

/// Values per motion, null for none.
pub(crate) fn values_json(values: Option<&BTreeMap<Motion, f64>>) -> Value {
    match values {
        Some(values) => Value::Object(
            values
                .iter()
                .map(|(m, v)| (m.as_str().to_owned(), json!(v)))
                .collect(),
        ),
        None => Value::Null,
    }
}

/// The document's methods of this module used across the model, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
pub(crate) trait JointsCrateOps<K: Kernel> {
    fn run_joint_command(&mut self, command: JointCommand) -> Result<Value, ApiError>;

    /// The `motion_link_offset` query.
    fn motion_link_offset_json(&self, query: MotionLinkOffsetQuery) -> Result<Value, ApiError>;

    /// The `joint_drag` query.
    fn joint_drag_json(&self, query: &JointDragQuery) -> Result<Value, ApiError>;

    /// The `joint_frame` query: an origin's frame as a joint would resolve
    /// it, at the marker, placed by the path's occurrences into the
    /// coordinates of the component the path starts in.
    fn joint_frame_json(&self, query: &JointFrameQuery) -> Result<Value, ApiError>;

    /// The `constraint_row` query: the kinds of a row's references, the
    /// types they fit (the likeliest first), what they measure where they
    /// are (an align's `offset`, the `angle` between their z axes, an
    /// insert's `twist`: the turn a locked insert records), and for a
    /// `type` whether they fit it.
    fn constraint_row_json(&self, query: &ConstraintRowQuery) -> Result<Value, ApiError>;

    /// The `joints` query: every joint and as-built joint in timeline
    /// order, the rigid groups in effect, and the degrees of freedom of
    /// each component with joints; without `dof`, those left out
    /// (mitcad#6427).
    fn joints_json(&self, dof: bool) -> Value;

    /// The `joint_dof` query: an occurrence's free motions in its parent
    /// component.
    fn joint_dof_json(&self, query: &JointDofQuery) -> Result<Value, ApiError>;

    /// The `joint_poses` query (mitcad#1701): Animate Joint's frames.
    fn joint_poses_json(&self, query: &JointPosesQuery) -> Result<Value, ApiError>;

    /// The `joint_holder` query (mitcad#1856): the component a joint's
    /// picks belong in.
    fn joint_holder_json(&self, query: &JointHolderQuery) -> Result<Value, ApiError>;

    /// The `joint_offset_snaps` query (mitcad#5789): the values a drag of
    /// a joint's offset snaps to, each with the faces it puts flush.
    fn joint_offset_snaps_json(&self, query: JointOffsetSnapsQuery) -> Result<Value, ApiError>;

    /// The `joint_gap` query (mitcad#6756): two origins as threaded ends.
    fn joint_gap_json(&self, query: JointGapQuery) -> Result<Value, ApiError>;
}

/// Two threaded ends where a joint puts them (mitcad#6756): which side is
/// the outside end, the gap and its default, how far the shoulder is from
/// the rim, the length the threads share (mm) and what they are to each
/// other, each note's name and words.
pub(crate) fn seat_json(seat: &ThreadSeat) -> Value {
    let notes: Vec<Value> = seat
        .notes
        .iter()
        .map(|note| json!({"note": note.as_str(), "message": note.text()}))
        .collect();
    json!({"outside": if seat.outside_a { "a" } else { "b" }, "gap": seat.gap,
           "default_gap": seat.default_gap, "open": seat.open,
           "engagement": seat.engagement, "notes": notes})
}

impl<K: Kernel> JointsCrateOps<K> for Document<K> {
    fn run_joint_command(&mut self, command: JointCommand) -> Result<Value, ApiError> {
        let component = |doc: &Self, c: &Option<String>| -> Result<ComponentUid, ApiError> {
            match c {
                Some(c) => doc.component_ref(c),
                None => Ok(doc.active_component()),
            }
        };
        let added = match command {
            JointCommand::AddJoint(input) => {
                let AddJoint {
                    kind,
                    slide_axis,
                    a,
                    b,
                    x_offset,
                    y_offset,
                    offset,
                    angle,
                    flip,
                    limits,
                    position,
                    start,
                    name,
                    component: c,
                    name_by_kind,
                    offset_from,
                    gap,
                } = *input;
                let c = component(self, &c)?;
                let offset_from = self.offset_from_input(c, offset_from)?;
                let def = JointDef {
                    kind,
                    slide_axis,
                    a: self
                        .origin_from(c, a)
                        .map_err(|e| ApiError(format!("a: {e}")))?,
                    b: self
                        .origin_from(c, b)
                        .map_err(|e| ApiError(format!("b: {e}")))?,
                    x_offset,
                    y_offset,
                    offset,
                    angle,
                    flip,
                    limits,
                    position,
                    start,
                    offset_from,
                    gap,
                    place: None,
                    aim: None,
                };
                let def = FeatureDef::Joint(def);
                // Named after its kind when asked (mitcad#5485).
                let name = match name {
                    None if name_by_kind => self.kind_name(&def),
                    name => name,
                };
                self.add_feature_to(&def, name.as_deref(), Some(c))?
            }
            JointCommand::AddAsBuiltJoint(input) => {
                let AddAsBuiltJoint {
                    kind,
                    slide_axis,
                    a,
                    b,
                    origin,
                    limits,
                    position,
                    name,
                    component: c,
                    slide_direction,
                    slide_reverse,
                } = *input;
                let c = component(self, &c)?;
                let def = AsBuiltJointDef {
                    kind,
                    slide_axis,
                    a: OccurrencePath(self.path_from(c, &a)?),
                    b: OccurrencePath(self.path_from(c, &b)?),
                    origin: origin
                        .map(|o| self.origin_from(c, o))
                        .transpose()
                        .map_err(|e| ApiError(format!("origin: {e}")))?,
                    relative: None,
                    limits,
                    position,
                    slide_direction: slide_direction
                        .map(|o| self.origin_from(c, o))
                        .transpose()
                        .map_err(|e| ApiError(format!("slide_direction: {e}")))?,
                    slide_reverse,
                };
                self.add_as_built_joint(&def, name.as_deref(), Some(c))?
            }
            JointCommand::AddRigidGroup {
                occurrences,
                name,
                component: c,
            } => {
                let c = component(self, &c)?;
                let mut picks = Vec::with_capacity(occurrences.len());
                for text in &occurrences {
                    let path = self.path_from(c, text)?;
                    if path.is_empty() {
                        return Err(ApiError(format!(
                            "{text}: a rigid group's occurrences are placed in {}",
                            self.assembly().name(c)
                        )));
                    }
                    picks.push(path);
                }
                // Through the Flexible placements the picks lie in
                // (mitcad#4009), else the occurrences placed in `c`.
                let members = rigid_group_members(self.assembly(), &picks);
                let def = FeatureDef::<ValueInput>::RigidGroup(RigidGroupDef::new(members));
                self.add_feature_to(&def, name.as_deref(), Some(c))?
            }
            JointCommand::DriveJoint {
                joint,
                values,
                occurrence: Some(occurrence),
            } => {
                // For a flexible occurrence alone (mitcad#1793).
                let uid = self.joint_ref(&joint)?;
                let o = self.occurrence_ref(&occurrence)?;
                let contact = self.drive_flexible_joint(o, uid, &values)?;
                let values = self.flexible_joint_values(o).remove(&uid);
                let mut result = json!({"uid": uid, "occurrence": o, "parameters": [],
                                        "values": values_json(values.as_ref())});
                // Stopped at a contact of a contact set (mitcad#1805), as
                // the joint's own drive is.
                if let Some((hit, fraction)) = &contact {
                    result["contact"] = self.contact_json(hit, *fraction);
                    result["warnings"] = json!([result["contact"]["message"]]);
                }
                return Ok(result);
            }
            JointCommand::DriveJoint {
                joint,
                values,
                occurrence: None,
            } => {
                let uid = self.joint_ref(&joint)?;
                let driven = self.drive_joint(uid, &values)?;
                let mut result = json!({"uid": uid, "parameters": driven.parameters});
                if let Some(joint) = self.joint_result(uid) {
                    result["state"] = json!(joint.state.as_str());
                    result["values"] = values_json(joint.values.as_ref());
                }
                // Stopped at a contact of a contact set (mitcad#454).
                if let Some((hit, fraction)) = &driven.contact {
                    result["contact"] = self.contact_json(hit, *fraction);
                    // What a panel says before it keeps it.
                    result["warnings"] = json!([result["contact"]["message"]]);
                }
                return Ok(result);
            }
            JointCommand::DragOccurrence {
                occurrence,
                point,
                from,
                target,
                ray,
            } => {
                let target = drag_target(target, ray)?;
                let path = self.drag_path(&occurrence)?;
                let dragged = self.drag_occurrence_toward(&path, point, from, target)?;
                return Ok(self.dragged_json(&dragged));
            }
            JointCommand::AddConstraintSet {
                rows,
                name,
                component: c,
            } => {
                let c = component(self, &c)?;
                let mut parsed = Vec::with_capacity(rows.len());
                for (i, mut row) in rows.into_iter().enumerate() {
                    let at = |e: String| ApiError(format!("rows[{i}]: {e}"));
                    // Occurrences by names become uid paths.
                    for key in ["a", "a2", "b", "b2"] {
                        let Some(text) = row
                            .get(key)
                            .and_then(|o| o.get("occurrence"))
                            .and_then(Value::as_str)
                        else {
                            continue;
                        };
                        let path = self
                            .path_from(c, text)
                            .map_err(|e| at(format!("{key}: {e}")))?;
                        row[key]["occurrence"] = json!(OccurrencePath(path).to_string());
                    }
                    parsed.push(
                        serde_json::from_value::<ConstraintRow<ValueInput>>(row)
                            .map_err(|e| at(e.to_string()))?,
                    );
                }
                let def = FeatureDef::ConstraintSet(ConstraintSetDef { rows: parsed });
                let added = self.add_feature_to(&def, name.as_deref(), Some(c))?;
                let mut result = json!({"uid": added.uid, "name": added.name,
                                        "parameters": added.parameters});
                if let Some(set) = self.constraint_result(added.uid) {
                    result["state"] = json!(set.state.as_str());
                    result["solved"] = json!(set.rows.iter().all(|r| r.holds));
                }
                return Ok(result);
            }
            JointCommand::AddMotionLink(input) => {
                let AddMotionLink {
                    a,
                    b,
                    mut coupling,
                    reverse,
                    offset,
                    as_built,
                    name,
                    component: c,
                    name_by_kind,
                } = *input;
                let c = component(self, &c)?;
                let def = self.link_def(c, &a, &b, &mut coupling, reverse, offset)?;
                // Named after its coupling when asked (mitcad#5485).
                let name = match name {
                    None if name_by_kind => self.kind_name(&FeatureDef::MotionLink(def.clone())),
                    name => name,
                };
                let added = self.add_motion_link(&def, as_built, name.as_deref(), Some(c))?;
                let mut result = json!({"uid": added.uid, "name": added.name,
                                        "parameters": added.parameters});
                if let Some(link) = self.link_result(added.uid) {
                    result["state"] = json!(link.state.as_str());
                    result["solved"] = json!(link.holds);
                }
                return Ok(result);
            }
        };
        let mut result = json!({"uid": added.uid, "name": added.name,
                                "parameters": added.parameters});
        if let Some(joint) = self.joint_result(added.uid) {
            result["state"] = json!(joint.state.as_str());
            result["solved"] = json!(joint.values.is_some());
        }
        Ok(result)
    }

    fn motion_link_offset_json(&self, query: MotionLinkOffsetQuery) -> Result<Value, ApiError> {
        let MotionLinkOffsetQuery {
            a,
            b,
            mut coupling,
            reverse,
            component,
        } = query;
        let c = match &component {
            Some(c) => self.component_ref(c)?,
            None => self.active_component(),
        };
        let def = self.link_def(c, &a, &b, &mut coupling, reverse, None)?;
        let offset = self.link_offset_as_built(&def, c)?;
        Ok(json!({"offset": offset}))
    }

    fn joint_drag_json(&self, query: &JointDragQuery) -> Result<Value, ApiError> {
        let target = drag_target(query.target, query.ray)?;
        let path = self.drag_path(&query.occurrence)?;
        let dragged = self.joint_drag_toward(&path, query.point, query.from, target)?;
        Ok(self.dragged_json(&dragged))
    }

    fn joint_holder_json(&self, query: &JointHolderQuery) -> Result<Value, ApiError> {
        let a = self.assembly();
        let active = match &query.component {
            Some(c) => self.component_ref(c)?,
            None => self.active_component(),
        };
        let mut paths = Vec::with_capacity(query.occurrences.len());
        for text in &query.occurrences {
            let path = find_path_from(a, ComponentUid::ROOT, text)
                .ok_or_else(|| ApiError(format!("no occurrence {text}")))?;
            paths.push(path);
        }
        let holder = joint_holder(a, &paths, active).map_err(ApiError)?;
        let path_text = |path: &[OccurrenceUid]| {
            path.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("/")
        };
        // A component's name by an occurrence placed in the holder, the
        // holder's own for its own geometry.
        let top_name = |top: Option<OccurrenceUid>| match top.and_then(|o| a.occurrence(o)) {
            Some(o) => a.name(o.component),
            None => a.name(holder.component),
        };
        let picks: Vec<Value> = holder
            .picks
            .iter()
            .map(|pick| {
                let top = pick.first().copied();
                json!({"path": path_text(pick.as_slice()), "top": top, "name": top_name(top),
                       "occurrence": top.map(|o| a.occurrence_name(o))})
            })
            .collect();
        let mut value = json!({
            "component": holder.component,
            "name": a.name(holder.component),
            "path": path_text(holder.path.as_slice()),
            "active": active,
            "active_name": a.name(active),
            "relation": holder.relation.as_str(),
            "picks": picks,
        });
        if let Some(whole) = holder.whole {
            value["whole"] = json!(top_name(Some(whole)));
            value["whole_occurrence"] = json!(whole);
        }
        if let Some(error) = &holder.error {
            value["error"] = json!(error);
        }
        // What the holder allows (mitcad#4005): a linked design changes
        // only with its own file; Flexible placements between the active
        // component and the holder may let the active component's feature
        // move the picks itself.
        let reach = self.joint_holder_reach(&holder, active);
        value["editable"] = json!(reach.editable);
        if let Some(linked) = reach.linked {
            value["linked"] = json!(linked);
            value["linked_name"] = json!(a.name(linked));
        }
        if let Some(route) = &reach.flexible {
            let names = |list: &[OccurrenceUid]| -> Vec<String> {
                list.iter().map(|o| a.occurrence_name(*o)).collect()
            };
            let mut flexible = json!({
                "occurrences": route.chain,
                "names": names(&route.chain),
                "make": route.make,
                "make_names": names(&route.make),
                "free": route.free(),
            });
            if let Some(held) = &route.held {
                flexible["held"] = json!(held);
            }
            value["flexible"] = flexible;
        }
        Ok(value)
    }

    fn joint_offset_snaps_json(&self, query: JointOffsetSnapsQuery) -> Result<Value, ApiError> {
        let component = match &query.component {
            Some(c) => self.component_ref(c)?,
            None => self.active_component(),
        };
        let axis = match query.field.as_str() {
            "x_offset" => 0,
            "y_offset" => 1,
            "offset" => 2,
            other => {
                return Err(ApiError(format!(
                    "field: {other} is none of x_offset, y_offset and offset"
                )));
            }
        };
        let a = self
            .origin_from(component, query.a)
            .map_err(|e| ApiError(format!("a: {e}")))?;
        let b = self
            .origin_from(component, query.b)
            .map_err(|e| ApiError(format!("b: {e}")))?;
        let from = query
            .from
            .map(|p| self.offset_pair_from(component, p))
            .transpose()?;
        if !query.angle.is_finite() {
            return Err(ApiError("angle must be finite".to_owned()));
        }
        let found = self
            .offset_snaps(
                component,
                &a,
                &b,
                query.angle,
                query.flip,
                axis,
                from.as_ref(),
                query.gap,
            )
            .map_err(ApiError)?;
        let side = |origin: &JointOrigin, geometry: &GeomRef| json!({"occurrence": origin.occurrence.to_string(), "geometry": geometry});
        let snaps: Vec<Value> = found
            .snaps
            .iter()
            .map(|s| json!({"value": s.value, "a": side(&a, &s.a), "b": side(&b, &s.b)}))
            .collect();
        Ok(json!({"snaps": snaps, "shift": found.shift}))
    }

    fn joint_gap_json(&self, query: JointGapQuery) -> Result<Value, ApiError> {
        let component = match &query.component {
            Some(c) => self.component_ref(c)?,
            None => self.active_component(),
        };
        let a = self
            .origin_from(component, query.a)
            .map_err(|e| ApiError(format!("a: {e}")))?;
        let b = self
            .origin_from(component, query.b)
            .map_err(|e| ApiError(format!("b: {e}")))?;
        let seat = self.thread_seat(&a, &b, query.flip, query.gap);
        Ok(json!({"threads": seat.as_ref().map(seat_json)}))
    }

    fn joint_frame_json(&self, query: &JointFrameQuery) -> Result<Value, ApiError> {
        let from = match &query.component {
            Some(c) => self.component_ref(c)?,
            None => ComponentUid::ROOT,
        };
        let frame = self
            .joint_frame_directed(
                from,
                &query.occurrence,
                &query.geometry,
                query.direction.as_deref(),
                query.frame_override.as_ref(),
            )
            .map_err(ApiError)?;
        let mut value = frame_json(&frame.frame);
        value["component"] = json!(frame.component);
        value["local"] = frame_json(&frame.local);
        Ok(value)
    }

    fn constraint_row_json(&self, query: &ConstraintRowQuery) -> Result<Value, ApiError> {
        let component = match &query.component {
            Some(c) => self.component_ref(c)?,
            None => self.active_component(),
        };
        let a2 = query.a2.as_ref().map(OriginInput::row_reference);
        let b2 = query.b2.as_ref().map(OriginInput::row_reference);
        let row = self
            .constraint_row(
                component,
                &query.a.row_reference(),
                &query.b.row_reference(),
                a2.as_ref(),
                b2.as_ref(),
                query.kind.map(|kind| RowTypeCheck {
                    kind,
                    parallel: query.parallel,
                }),
            )
            .map_err(ApiError)?;
        let types: Vec<&str> = row
            .types
            .iter()
            .copied()
            .map(ConstraintType::as_str)
            .collect();
        let mut value = json!({
            "kinds": {"a": row.a.kind.as_str(), "b": row.b.kind.as_str()},
            "types": types,
            "type": types.first(),
            "measures": row.measures,
        });
        if let Some(fits) = row.fits {
            value["fits"] = json!(fits.is_ok());
            if let Err(e) = fits {
                value["error"] = json!(e.message);
                if let Some(reference) = e.reference {
                    value["reference"] = json!(reference);
                }
            }
        }
        Ok(value)
    }

    fn joints_json(&self, dof: bool) -> Value {
        let a = self.assembly();
        let mut joints = Vec::new();
        let mut constraints = Vec::new();
        let mut links = Vec::new();
        let mut components: Vec<ComponentUid> = Vec::new();
        for entry in self.features() {
            if !matches!(
                entry.def,
                FeatureDef::Joint(_)
                    | FeatureDef::AsBuiltJoint(_)
                    | FeatureDef::RigidGroup(_)
                    | FeatureDef::ConstraintSet(_)
                    | FeatureDef::MotionLink(_)
            ) {
                continue;
            }
            if !components.contains(&entry.component) {
                components.push(entry.component);
            }
            if matches!(entry.def, FeatureDef::MotionLink(_)) {
                links.push(self.link_json(entry.uid));
            } else if matches!(entry.def, FeatureDef::ConstraintSet(_)) {
                constraints.push(self.constraint_json(entry.uid));
            } else if !matches!(entry.def, FeatureDef::RigidGroup(_)) {
                joints.push(self.joint_json(entry.uid, self.joint_result(entry.uid)));
            }
        }
        // The parents of flexible occurrences, whose solves take their
        // joints (mitcad#1793).
        for o in a.occurrences.iter().filter(|o| o.flexible.is_some()) {
            if !components.contains(&o.parent) {
                components.push(o.parent);
            }
        }
        let groups: Vec<Value> = self
            .features()
            .filter(|f| matches!(f.def, FeatureDef::RigidGroup(_)))
            .map(|f| {
                let FeatureDef::RigidGroup(g) = &f.def else {
                    unreachable!()
                };
                let active = self.rigid_group_in_effect(f.uid);
                let status = self.status(f.uid);
                let warnings = self.warnings(f.uid);
                // The members' occurrences, and their paths through
                // Flexible placements (mitcad#4009).
                let placed = g.placed();
                let mut value = json!({
                    "uid": f.uid,
                    "name": f.name,
                    "component": f.component,
                    "occurrences": placed,
                    "paths": g.occurrences,
                    "names": placed.iter().map(|o| a.occurrence_name(*o)).collect::<Vec<_>>(),
                    "active": active,
                    "status": status_text(status, warnings),
                    "error": status.and_then(FeatureStatus::error),
                });
                add_feature_notices(&mut value, status, warnings, None, f.uid);
                value
            })
            .collect();
        // Flexible occurrences (mitcad#1793): their own values of their
        // components' joints at the marker.
        let flexible: Vec<Value> = a
            .occurrences
            .iter()
            .filter(|o| o.flexible.is_some())
            .map(|o| {
                let values: Map<String, Value> = self
                    .flexible_joint_values(o.uid)
                    .iter()
                    .map(|(uid, v)| (uid.to_string(), values_json(Some(v))))
                    .collect();
                json!({"occurrence": o.uid, "name": a.occurrence_name(o.uid),
                       "component": o.component, "parent": o.parent, "values": values})
            })
            .collect();
        let mut value = json!({"joints": joints, "rigid_groups": groups,
                               "constraints": constraints, "links": links,
                               "flexible": flexible});
        if dof {
            let reports: Vec<Value> = components
                .iter()
                .map(|c| {
                    let report = self.joint_dof(*c);
                    json!({
                        "component": c,
                        "total": report.total,
                        "overconstrained": report.overconstrained,
                        "redundant": report.redundant,
                        "conflicting": report.conflicting,
                        "units": report.units.iter().map(|u| self.unit_json(u)).collect::<Vec<_>>(),
                    })
                })
                .collect();
            value["dof"] = json!(reports);
        }
        value
    }

    fn joint_dof_json(&self, query: &JointDofQuery) -> Result<Value, ApiError> {
        let uid = self.occurrence_ref(&query.occurrence)?;
        let a = self.assembly();
        let parent = a.occurrence(uid).expect("found").parent;
        // A pattern's copy before the pattern has placed it is no part of
        // the joints' analysis (mitcad#7018).
        if self.placement(uid).is_none() {
            return Err(ApiError(DOF_NOT_PLACED.to_owned()));
        }
        let report = self.joint_dof(parent);
        let unit = report
            .units
            .iter()
            .find(|u| u.under.is_empty() && u.occurrences.contains(&uid))
            .ok_or_else(|| ApiError(DOF_NOT_ANALYZED.to_owned()))?;
        let joints: Vec<Value> = unit
            .joints
            .iter()
            .filter_map(|j| {
                let result = self.joint_result(*j)?;
                let mine = |path: &[OccurrenceUid]| {
                    path.first().is_some_and(|o| unit.occurrences.contains(o))
                };
                let other = if mine(&result.a) {
                    &result.b
                } else {
                    &result.a
                };
                let name = self.feature(*j).map(|f| f.name.clone());
                Some(json!({
                    "uid": j,
                    "name": name,
                    "kind": result.kind.as_str(),
                    "other": if other.is_empty() { a.name(parent) } else { a.path_name(other) },
                    "motions": motions_json(&result.kind.motions(result.slide)),
                }))
            })
            .collect();
        let motions = if unit.grounded {
            json!([])
        } else {
            match unit.joints.as_slice() {
                [] => motions_json(&Motion::ALL),
                [one] => match self.joint_result(*one) {
                    Some(r) => motions_json(&r.kind.motions(r.slide)),
                    None => Value::Null,
                },
                _ => Value::Null,
            }
        };
        Ok(json!({
            "occurrence": uid,
            "name": a.occurrence_name(uid),
            "component": parent,
            "grounded": unit.grounded,
            "group": unit.occurrences,
            "dof": unit.dof,
            "mobile": unit.mobile,
            "motions": motions,
            "joints": joints,
            // A part BUILD placed does not drag (mitcad#2088).
            "held": self.build_drag_refusal(uid),
        }))
    }

    fn joint_poses_json(&self, query: &JointPosesQuery) -> Result<Value, ApiError> {
        let uid = self.joint_ref(&query.joint)?;
        let occurrence = query
            .occurrence
            .as_deref()
            .map(|o| self.occurrence_ref(o))
            .transpose()?;
        let poses = self.joint_poses_in(uid, occurrence, query.motion, &query.values)?;
        let frames: Vec<Value> = poses
            .iter()
            .map(|pose| {
                let placements: Vec<Value> = pose
                    .placements
                    .iter()
                    .map(|(path, t)| {
                        let path: Vec<String> = path.iter().map(ToString::to_string).collect();
                        json!({"path": path.join("/"),
                               "transform": mitcad_model::assembly::matrix4(t)})
                    })
                    .collect();
                let values: Map<String, Value> = pose
                    .values
                    .iter()
                    .map(|(joint, v)| (joint.to_string(), values_json(Some(v))))
                    .collect();
                json!({"placements": placements, "values": values})
            })
            .collect();
        Ok(json!({"frames": frames}))
    }
}

/// The document's methods used only in this module, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
trait JointsLocal<K: Kernel> {
    /// An occurrence path from `component`: uids (`O1/O4`), names
    /// (`Arm:1/Pin:2`), or empty for the component's own geometry.
    fn path_from(
        &self,
        component: ComponentUid,
        text: &str,
    ) -> Result<Vec<OccurrenceUid>, ApiError>;

    fn origin_from(
        &self,
        component: ComponentUid,
        input: OriginInput,
    ) -> Result<JointOrigin, ApiError>;

    /// An offset's references (mitcad#5789) with paths from `component`.
    fn offset_pair_from(
        &self,
        component: ComponentUid,
        input: OffsetPairInput,
    ) -> Result<OffsetReference, ApiError>;

    /// `add_joint`'s `offset_from` (mitcad#5789).
    fn offset_from_input(
        &self,
        component: ComponentUid,
        input: OffsetFromInput,
    ) -> Result<OffsetFrom, ApiError>;

    /// Joint origins in a command's JSON (objects with `geometry` and an
    /// `occurrence` path by uids or names from `component`): their paths
    /// as uids.
    fn paths_to_uids(&self, component: ComponentUid, value: &mut Value) -> Result<(), ApiError>;

    /// A motion link's definition from a command's fields: joints by uid or
    /// name, occurrences of picked geometry by names too.
    fn link_def(
        &self,
        component: ComponentUid,
        a: &MotionInput,
        b: &MotionInput,
        coupling: &mut Value,
        reverse: bool,
        offset: Option<ValueInput>,
    ) -> Result<MotionLinkDef<ValueInput>, ApiError>;

    /// A motion link's state for the `joints` query (mitcad#466).
    fn link_json(&self, uid: FeatureUid) -> Value;

    /// A joint by uid or name.
    fn joint_ref(&self, text: &str) -> Result<FeatureUid, ApiError>;

    fn dragged_json(&self, dragged: &Dragged) -> Value;

    /// A link side's flexible occurrence (mitcad#1793), placed in the
    /// link's component.
    fn link_occurrence(
        &self,
        component: ComponentUid,
        text: &Option<String>,
    ) -> Result<Option<OccurrenceUid>, ApiError>;

    /// The occurrence a drag takes: a path from the root (`O1/O3`,
    /// `Hinge:1/Arm:1`), so that an occurrence inside a flexible one
    /// drags in its parent (mitcad#1793), or a uid or name alone.
    fn drag_path(&self, text: &str) -> Result<Vec<OccurrenceUid>, ApiError>;

    fn joint_json(&self, uid: FeatureUid, result: Option<&JointResult>) -> Value;

    /// One side of a joint or constraint row in the `joints` query
    /// (mitcad#523): `occurrence` (the path's names) and `path` (uids) from
    /// the feature's component, `geometry` (the reference as the
    /// definition stores it), `on` (what it is: [`Self::geometry_on`]),
    /// `frame_override` when it has one, and `component`, the one the path
    /// ends in (left out when the path leads nowhere).
    fn origin_side_json(&self, component: ComponentUid, origin: &JointOrigin) -> Value;

    /// What a side's reference is, for the application's joint highlight:
    /// `face`, `edge`, `vertex`, `body`, `sketch_curve`, `sketch_point`,
    /// `origin` (an origin plane, axis or the origin), `construction` (a
    /// construction plane, axis or point), `joint_origin`, `fixed` (a
    /// fixed plane, axis or point, in no geometry) or `mount` (a derived
    /// part's mount frame).
    fn geometry_on(&self, geometry: &GeomRef) -> &'static str;

    fn constraint_json(&self, uid: FeatureUid) -> Value;

    fn unit_json(&self, unit: &DofUnit) -> Value;
}

impl<K: Kernel> JointsLocal<K> for Document<K> {
    fn path_from(
        &self,
        component: ComponentUid,
        text: &str,
    ) -> Result<Vec<OccurrenceUid>, ApiError> {
        self.occurrence_path_from(component, text).map_err(ApiError)
    }

    fn origin_from(
        &self,
        component: ComponentUid,
        input: OriginInput,
    ) -> Result<JointOrigin, ApiError> {
        Ok(JointOrigin {
            occurrence: OccurrencePath(self.path_from(component, &input.occurrence)?),
            geometry: input.geometry,
            direction: input.direction,
            frame_override: input.frame_override,
        })
    }

    fn offset_pair_from(
        &self,
        component: ComponentUid,
        input: OffsetPairInput,
    ) -> Result<OffsetReference, ApiError> {
        Ok(OffsetReference {
            a: self
                .origin_from(component, input.a)
                .map_err(|e| ApiError(format!("a: {e}")))?,
            b: self
                .origin_from(component, input.b)
                .map_err(|e| ApiError(format!("b: {e}")))?,
        })
    }

    fn offset_from_input(
        &self,
        component: ComponentUid,
        input: OffsetFromInput,
    ) -> Result<OffsetFrom, ApiError> {
        let pair = |field: &str, p: Option<OffsetPairInput>| {
            p.map(|p| {
                self.offset_pair_from(component, p)
                    .map(Box::new)
                    .map_err(|e| ApiError(format!("offset_from: {field}: {}", e.0)))
            })
            .transpose()
        };
        Ok(OffsetFrom {
            x_offset: pair("x_offset", input.x_offset)?,
            y_offset: pair("y_offset", input.y_offset)?,
            offset: pair("offset", input.offset)?,
        })
    }

    fn paths_to_uids(&self, component: ComponentUid, value: &mut Value) -> Result<(), ApiError> {
        match value {
            Value::Object(map) => {
                if map.contains_key("geometry")
                    && let Some(Value::String(text)) = map.get("occurrence")
                {
                    let path = self.path_from(component, text)?;
                    map.insert(
                        "occurrence".to_owned(),
                        json!(OccurrencePath(path).to_string()),
                    );
                }
                for v in map.values_mut() {
                    self.paths_to_uids(component, v)?;
                }
            }
            Value::Array(items) => {
                for v in items {
                    self.paths_to_uids(component, v)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn link_def(
        &self,
        component: ComponentUid,
        a: &MotionInput,
        b: &MotionInput,
        coupling: &mut Value,
        reverse: bool,
        offset: Option<ValueInput>,
    ) -> Result<MotionLinkDef<ValueInput>, ApiError> {
        self.paths_to_uids(component, coupling)?;
        let coupling = serde_json::from_value::<Coupling<ValueInput>>(coupling.clone())
            .map_err(|e| ApiError(format!("coupling: {e}")))?;
        Ok(MotionLinkDef {
            a: LinkedMotion {
                occurrence: self.link_occurrence(component, &a.occurrence)?,
                joint: self.joint_ref(&a.joint)?,
                motion: a.motion,
            },
            b: LinkedMotion {
                occurrence: self.link_occurrence(component, &b.occurrence)?,
                joint: self.joint_ref(&b.joint)?,
                motion: b.motion,
            },
            coupling,
            reverse,
            offset,
        })
    }

    fn link_json(&self, uid: FeatureUid) -> Value {
        let entry = self.feature(uid).expect("a feature of the document");
        let FeatureDef::MotionLink(link) = &entry.def else {
            unreachable!("motion links only")
        };
        let status = self.status(uid);
        let warnings = self.warnings(uid);
        let name = |f: FeatureUid| {
            self.feature(f)
                .map_or_else(|| f.to_string(), |e| e.name.clone())
        };
        // A joint inside a flexible occurrence (mitcad#1793): `occurrence`.
        let side = |m: &LinkedMotion| {
            let mut value =
                json!({"joint": m.joint, "name": name(m.joint), "motion": m.motion.as_str()});
            if let Some(o) = m.occurrence {
                value["occurrence"] = json!(o);
                value["occurrence_name"] = json!(self.assembly().occurrence_name(o));
            }
            value
        };
        let mut value = json!({
            "uid": uid,
            "name": entry.name,
            "type": entry.def.type_name(),
            "component": entry.component,
            "coupling": link.coupling.type_name(),
            "a": side(&link.a),
            "b": side(&link.b),
            "reverse": link.reverse,
            "status": status_text(status, warnings),
            "error": status.and_then(FeatureStatus::error),
        });
        add_feature_notices(&mut value, status, warnings, None, uid);
        match self.link_result(uid) {
            Some(r) => {
                value["state"] = json!(r.state.as_str());
                value["solved"] = json!(r.holds);
                if let Some(ratio) = r.ratio {
                    value["ratio"] = json!(ratio);
                }
                value["offset"] = json!(r.offset);
                if let Some((va, vb)) = r.values {
                    value["values"] = json!({"a": va, "b": vb});
                }
                if let mitcad_model::joints::JointState::Placed(moved) = &r.state {
                    value["moved"] = json!(moved);
                }
            }
            None => {
                let state = match status_text(status, warnings) {
                    "error" => "failed",
                    other => other,
                };
                value["state"] = json!(state);
                value["solved"] = json!(false);
            }
        }
        value
    }

    fn joint_ref(&self, text: &str) -> Result<FeatureUid, ApiError> {
        let is_joint =
            |def: &FeatureDef| matches!(def, FeatureDef::Joint(_) | FeatureDef::AsBuiltJoint(_));
        // The joint of a name it shares with other features (mitcad#1107).
        let found = self
            .feature_by_text(text, Some(&is_joint))?
            .ok_or_else(|| ApiError(format!("no joint {text}")))?;
        match found.def {
            FeatureDef::Joint(_) | FeatureDef::AsBuiltJoint(_) => Ok(found.uid),
            _ => Err(ApiError(format!("{} is not a joint", found.name))),
        }
    }

    fn dragged_json(&self, dragged: &Dragged) -> Value {
        let a = self.assembly();
        let placements: Vec<Value> = dragged
            .placements
            .iter()
            .map(|(o, t)| {
                json!({"occurrence": o, "name": a.occurrence_name(*o),
                       "transform": matrix_rows(t)})
            })
            .collect();
        let values: Map<String, Value> = dragged
            .values
            .iter()
            .map(|(uid, v)| (uid.to_string(), values_json(Some(v))))
            .collect();
        let mut value = json!({"placements": placements, "values": values});
        // Inside flexible occurrences (mitcad#1793): the occurrences that
        // moved there and their joints' values, each for its flexible
        // occurrence alone.
        if !dragged.flexed.is_empty() || !dragged.flex_values.is_empty() {
            value["flexed"] = json!(
                dragged
                    .flexed
                    .iter()
                    .map(|((within, o), t)| {
                        let mut entry = json!({"flexible": within.last(), "occurrence": o,
                                               "name": a.occurrence_name(*o),
                                               "transform": matrix_rows(t)});
                        // Inside flexible occurrences nested in each other
                        // (mitcad#1805): the whole chain, outermost first.
                        if within.len() > 1 {
                            entry["within"] = json!(within);
                        }
                        entry
                    })
                    .collect::<Vec<_>>()
            );
            let flex_values: Map<String, Value> = dragged
                .flex_values
                .iter()
                .map(|(f, joints)| {
                    let joints: Map<String, Value> = joints
                        .iter()
                        .map(|(uid, v)| (uid.to_string(), values_json(Some(v))))
                        .collect();
                    (f.to_string(), Value::Object(joints))
                })
                .collect();
            value["flexible_values"] = Value::Object(flex_values);
        }
        // Where the occurrences that move are in the design, as a preview's
        // `placements` (a path of uids from the root, 4 x 4).
        value["design"] = json!(
            self.dragged_in_design(dragged)
                .iter()
                .map(|(path, t)| {
                    let path: Vec<String> = path.iter().map(ToString::to_string).collect();
                    json!({"path": path.join("/"),
                           "transform": mitcad_model::assembly::matrix4(t)})
                })
                .collect::<Vec<_>>()
        );
        // Stopped at a contact of a contact set (mitcad#454).
        if let Some(hit) = &dragged.contact {
            value["contact"] = self.contact_json(hit, 1.0);
            if let Some(contact) = value["contact"].as_object_mut() {
                contact.remove("fraction");
            }
        }
        // Where the grabbed point was pulled to (mitcad#3048): the next
        // preview of the same drag, and its release, go on from there.
        if let Some(reached) = dragged.reached {
            value["reached"] = json!(reached);
        }
        value
    }

    fn link_occurrence(
        &self,
        component: ComponentUid,
        text: &Option<String>,
    ) -> Result<Option<OccurrenceUid>, ApiError> {
        let Some(text) = text else {
            return Ok(None);
        };
        match self.path_from(component, text)?.as_slice() {
            [o] => Ok(Some(*o)),
            _ => Err(ApiError(format!(
                "{text}: a link's joint is in an occurrence placed in {}",
                self.assembly().name(component)
            ))),
        }
    }

    fn drag_path(&self, text: &str) -> Result<Vec<OccurrenceUid>, ApiError> {
        if text.contains('/') {
            return self
                .assembly()
                .find_path(text)
                .ok_or_else(|| ApiError(format!("no occurrence {text}")));
        }
        Ok(vec![self.occurrence_ref(text)?])
    }

    fn joint_json(&self, uid: FeatureUid, result: Option<&JointResult>) -> Value {
        let a = self.assembly();
        let entry = self.feature(uid).expect("a feature of the document");
        let status = self.status(uid);
        let warnings = self.warnings(uid);
        let (kind, slide, limits, position, a_path, b_path) = match &entry.def {
            FeatureDef::Joint(j) => (
                j.kind,
                j.slide_axis,
                &j.limits,
                &j.position,
                &j.a.occurrence,
                &j.b.occurrence,
            ),
            FeatureDef::AsBuiltJoint(j) => {
                (j.kind, j.slide_axis, &j.limits, &j.position, &j.a, &j.b)
            }
            _ => unreachable!("joints only"),
        };
        let side =
            |path: &OccurrencePath| json!({"occurrence": a.path_name(&path.0), "path": path.0});
        // What each side is on (mitcad#523): a joint's origins with their
        // geometry, an as-built joint's occurrences and its motion origin.
        let (a_side, b_side, origin_side) = match &entry.def {
            FeatureDef::Joint(j) => (
                self.origin_side_json(entry.component, &j.a),
                self.origin_side_json(entry.component, &j.b),
                None,
            ),
            FeatureDef::AsBuiltJoint(j) => {
                let occurrence_side = |path: &OccurrencePath| {
                    let mut value = side(path);
                    value["on"] = json!("occurrence");
                    if let Ok(end) = path_component(a, entry.component, &path.0) {
                        value["component"] = json!(end);
                    }
                    value
                };
                (
                    occurrence_side(a_path),
                    occurrence_side(b_path),
                    j.origin
                        .as_ref()
                        .map(|o| self.origin_side_json(entry.component, o)),
                )
            }
            _ => unreachable!("joints only"),
        };
        let mut value = json!({
            "uid": uid,
            "name": entry.name,
            "type": entry.def.type_name(),
            "kind": kind.as_str(),
            "component": entry.component,
            "a": a_side,
            "b": b_side,
            "motions": motions_json(&kind.motions(slide)),
            "status": status_text(status, warnings),
            "error": status.and_then(FeatureStatus::error),
        });
        add_feature_notices(&mut value, status, warnings, None, uid);
        if let Some(origin) = origin_side {
            value["origin"] = origin;
        }
        if kind == JointKind::Slider {
            value["slide_axis"] = json!(slide);
        }
        // An as-built slider's picked line (mitcad#3856).
        if let FeatureDef::AsBuiltJoint(j) = &entry.def
            && let Some(line) = &j.slide_direction
        {
            value["slide_direction"] = self.origin_side_json(entry.component, line);
            value["slide_reverse"] = json!(j.slide_reverse);
        }
        // What the offsets are measured from (mitcad#5789), and the plain
        // offsets the joint placed by: a cleared reference keeps that value.
        if let FeatureDef::Joint(j) = &entry.def {
            let mut from = Map::new();
            for (field, _, reference) in j.offset_from.rows() {
                if let Some(r) = reference {
                    from.insert(
                        field.to_owned(),
                        json!({"a": self.origin_side_json(entry.component, &r.a),
                               "b": self.origin_side_json(entry.component, &r.b)}),
                    );
                }
            }
            if !from.is_empty() {
                value["offset_from"] = Value::Object(from);
            }
            if let Some([x, y, z]) = result.and_then(|r| r.offsets) {
                value["offsets"] = json!({"x_offset": x, "y_offset": y, "offset": z});
            }
            // Two threaded ends (mitcad#6756).
            if let Some(seat) = result.and_then(|r| r.seat.as_ref()) {
                value["threads"] = seat_json(seat);
            }
        }
        let mut limit_map = Map::new();
        for (m, [min, max, rest]) in limit_values(self.parameters(), limits) {
            let mut l = Map::new();
            for (key, v) in [("min", min), ("max", max), ("rest", rest)] {
                if let Some(v) = v {
                    l.insert(key.to_owned(), json!(v));
                }
            }
            // Back to the rest value when a drag lets go (mitcad#2812).
            if limits.get(&m).is_some_and(|limit| limit.return_on_release) {
                l.insert("return_on_release".to_owned(), json!(true));
            }
            limit_map.insert(m.as_str().to_owned(), Value::Object(l));
        }
        value["limits"] = Value::Object(limit_map);
        let params = self.parameters();
        let driven: BTreeMap<Motion, f64> = position
            .iter()
            .filter_map(|(m, id)| Some((*m, params.value(*id)?)))
            .collect();
        value["position"] = values_json(Some(&driven));
        match result {
            Some(r) => {
                value["state"] = json!(r.state.as_str());
                // Holds at the marker (a later feature may move a side).
                value["solved"] = json!(r.values.is_some());
                if r.values.is_none() {
                    value["message"] = json!(
                        "the joint does not hold at the marker: a later feature moved a side"
                    );
                }
                if let mitcad_model::joints::JointState::Placed(moved) = &r.state {
                    value["moved"] = json!(moved);
                }
                value["values"] = values_json(r.values.as_ref());
                value["within_limits"] = json!(r.beyond_limits.is_empty());
                if !r.beyond_limits.is_empty() {
                    value["beyond_limits"] = motions_json(&r.beyond_limits);
                }
                value["frames"] = frames_json(r);
            }
            None => {
                let state = match status_text(status, warnings) {
                    "error" => "failed",
                    other => other,
                };
                value["state"] = json!(state);
                value["solved"] = json!(false);
            }
        }
        value
    }

    fn origin_side_json(&self, component: ComponentUid, origin: &JointOrigin) -> Value {
        let a = self.assembly();
        let mut value = json!({
            "occurrence": a.path_name(&origin.occurrence.0),
            "path": origin.occurrence.0,
            "geometry": origin.geometry,
            "on": self.geometry_on(&origin.geometry),
        });
        if let Some(d) = &origin.direction {
            value["direction"] = json!(d);
        }
        if let Some(o) = &origin.frame_override {
            value["frame_override"] = json!(o);
        }
        if let Ok(end) = path_component(a, component, &origin.occurrence.0) {
            value["component"] = json!(end);
        }
        value
    }

    fn geometry_on(&self, geometry: &GeomRef) -> &'static str {
        match geometry {
            GeomRef::Origin(_) => "origin",
            GeomRef::Datum(uid) => match self.feature(*uid).map(|f| &f.def) {
                Some(FeatureDef::JointOrigin(_)) => "joint_origin",
                _ => "construction",
            },
            GeomRef::Face { .. } => "face",
            GeomRef::Edge { .. } => "edge",
            GeomRef::Vertex { .. } => "vertex",
            GeomRef::Body(_) => "body",
            GeomRef::SketchCurves { .. } => "sketch_curve",
            GeomRef::SketchPoint { .. } => "sketch_point",
            GeomRef::FixedPlane { .. } | GeomRef::FixedAxis { .. } | GeomRef::FixedPoint(_) => {
                "fixed"
            }
            GeomRef::Mount { .. } => "mount",
            GeomRef::FeatureCurve(_) => "feature_curve",
        }
    }

    fn constraint_json(&self, uid: FeatureUid) -> Value {
        let entry = self.feature(uid).expect("a feature of the document");
        let FeatureDef::ConstraintSet(set) = &entry.def else {
            unreachable!("constraint sets only")
        };
        let status = self.status(uid);
        let warnings = self.warnings(uid);
        let result = self.constraint_result(uid);
        let rows: Vec<Value> = set
            .rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let mut value = json!({
                    "row": i + 1,
                    "type": row.kind.as_str(),
                    "a": self.origin_side_json(entry.component, &row.a),
                    "b": self.origin_side_json(entry.component, &row.b),
                });
                for (key, second) in [("a2", &row.a2), ("b2", &row.b2)] {
                    if let Some(o) = second {
                        value[key] = self.origin_side_json(entry.component, o);
                    }
                }
                if let Some(r) = result.and_then(|r| r.rows.get(i)) {
                    value["holds"] = json!(r.holds);
                    if let Some(v) = r.value {
                        value["value"] = json!(v);
                    }
                    // The later feature that moved it off (mitcad#3727).
                    if let Some(by) = r.moved_off_by {
                        value["moved_off_by"] = json!(by);
                    }
                }
                value
            })
            .collect();
        let mut value = json!({
            "uid": uid,
            "name": entry.name,
            "type": entry.def.type_name(),
            "component": entry.component,
            "rows": rows,
            "status": status_text(status, warnings),
            "error": status.and_then(FeatureStatus::error),
        });
        add_feature_notices(&mut value, status, warnings, None, uid);
        match result {
            Some(r) => {
                value["state"] = json!(r.state.as_str());
                if let mitcad_model::joints::JointState::Placed(moved) = &r.state {
                    value["moved"] = json!(moved);
                }
                value["solved"] = json!(r.rows.iter().all(|row| row.holds));
            }
            None => {
                let state = match status_text(status, warnings) {
                    "error" => "failed",
                    other => other,
                };
                value["state"] = json!(state);
                value["solved"] = json!(false);
            }
        }
        value
    }

    fn unit_json(&self, unit: &DofUnit) -> Value {
        let a = self.assembly();
        let mut value = json!({
            "occurrences": unit.occurrences,
            "names": unit.occurrences.iter().map(|o| a.occurrence_name(*o)).collect::<Vec<_>>(),
            "grounded": unit.grounded,
            "dof": unit.dof,
            "mobile": unit.mobile,
            "joints": unit.joints,
        });
        // A part BUILD placed does not drag (mitcad#2088): why, in words.
        if unit.under.is_empty()
            && let Some(why) = unit
                .occurrences
                .iter()
                .find_map(|o| self.build_drag_refusal(*o))
        {
            value["held"] = json!(why);
        }
        // Inside a flexible occurrence (mitcad#1793); nested in others, the
        // whole chain, outermost first (mitcad#1805).
        if let Some(under) = unit.under.last() {
            value["under"] = json!(under);
            if unit.under.len() > 1 {
                value["within"] = json!(unit.under);
            }
        }
        value
    }
}
