// SPDX-License-Identifier: MIT
//! Piping (mitcad#7161; `reference/build.md`, "Piping"): pipe lines from
//! library components joined end by end. `build_piping` places the
//! component the choices come to ([`crate::piping_choice`]) by one of its
//! ends on the end, the hole, the round end or the flat face picked;
//! `build_piping_edit` changes a placed one and keeps what is joined to it.
//!
//! A placed component is an ordinary library component with options, joined
//! by the joint its mount frame asks for:
//!
//! - its angle is measured from where the end's x axis lies along an axis of
//!   the component when the line runs along one ([`base_angle`]); between
//!   two flanges it is a whole number of bolt holes;
//! - its depth is the joint's Z Offset, a thread's its Gap;
//! - a pipe that runs to another end or a face has its length from a bound
//!   length, so that it follows them;
//! - to an end a little aside a pipe is laid straight, and the angle stays in
//!   its two joints, up to the Allowed Angle ([`allowed_angle`]): its joint
//!   is aimed at the far end ([`JointAim`]) and its length is the way between
//!   the two ends.
//!
//! A flange set and a weld seam are made in the same undo step
//! (`piping_set.rs`). The seams of an edited component follow it there.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::geometry::{dot, sub, unit};
use crate::parts::as_input;
use crate::piping_choice::{
    Chosen, Picked, PipingChoice, Target, choose, choose_for_edit, side_meant, size_name_of,
};
use crate::place::{add_feature, move_before, refuse};
use crate::prelude::*;
use mitcad_model::expr::Unit;
use mitcad_model::features::bound_length::{
    BoundFrom, BoundLengthDef, BoundMode, BoundTo, RayDirection, ShiftAxis,
};
use mitcad_model::features::joint::straight_way;
use mitcad_model::features::{
    FeatureDef, GeomRef, JointAim, JointDef, JointOrigin, OccurrencePath, PortJoint, ValueInput,
};
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::internal::build::value_in;
use mitcad_model::internal::features::measure_bound_length;
use mitcad_model::internal::joints::{
    find_path_from, frame_parts, joint_origin_frame, origin_frame,
};
use mitcad_model::kernel::Kernel;
use mitcad_model::pipe_fit::{
    DepthKind, EndDepth, FitNote, PipeEnd, angle_steps, body_depth, depth, fit, kept_angle,
};
use mitcad_model::piping_parts::{PipeShape, PipingPart};
use mitcad_model::thread_seat::{ThreadedEnd, seat};
use mitcad_model::transform::Transform;
use mitcad_model::{
    Document, EndPick, InsertOptions, LibraryPart, ModelError, MountAim, MountAt, MountInput,
    MountOptions, MountSource, MountSpec, MountThreadSide, OptionsChange, PlacedEnd, PlacedPiping,
    ReplaceOptions, ReplaceWith,
};

/// How far the far end of a pipe may lie off its axis, mm.
const ON_AXIS: f64 = 0.01;

/// How squarely two ends face each other: the sine of the angle between
/// them, 0.01 mm on a pipe of ten metres.
const IN_LINE: f64 = 1e-6;

/// How much a pipe between two ends may stand aslant in each of its joints
/// unless it is said, radians: joints that are pushed, screwed or glued
/// together give that much. A weld and a flange stand square.
const GIVES: f64 = std::f64::consts::PI / 180.0;

/// The Allowed Angle of a pipe whose ends and the ends it is between are
/// joined by `joints`, unless it is said, radians.
pub fn allowed_angle(joints: impl IntoIterator<Item = PortJoint>) -> f64 {
    let square = |joint| {
        matches!(
            joint,
            PortJoint::ButtWeld | PortJoint::SocketWeld | PortJoint::Flange
        )
    };
    if joints.into_iter().any(square) {
        0.0
    } else {
        GIVES
    }
}

/// `build_piping`'s and the panel's fields.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct PipingInput {
    pub choice: PipingChoice,
    /// What the component is joined to; left out: it goes to the origin of
    /// the active component.
    pub at: Option<MountAt>,
    /// From where 0° is ([`base_angle`]).
    pub rotate: Option<ValueInput>,
    /// The joint's Gap, Insertion Depth, Root Gap or Gasket; left out: the
    /// components' own.
    pub depth: Option<ValueInput>,
    /// A pipe's length; left out: its design's.
    pub length: Option<ValueInput>,
    /// Where a pipe ends instead: another end or a flat face.
    pub to: Option<MountAt>,
    /// How much a pipe that runs to an end may stand aslant in its joints;
    /// left out: [`allowed_angle`].
    pub allowed_angle: Option<ValueInput>,
    /// Matching Flange, Gasket and Bolts.
    pub flange_set: bool,
    /// Weld Seam.
    pub weld_seam: bool,
    /// Modeled Threads, of a component that offers it (`Picked::threads`).
    pub modeled_threads: bool,
}

/// `build_piping_edit`'s fields: a placed component as it is to be. (What it is
/// joined to stays.)
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PipingEdit {
    /// Its occurrence, a path from the active component.
    pub occurrence: String,
    #[serde(default)]
    pub choice: PipingChoice,
    #[serde(default)]
    pub rotate: Option<ValueInput>,
    #[serde(default)]
    pub depth: Option<ValueInput>,
    #[serde(default)]
    pub length: Option<ValueInput>,
    #[serde(default)]
    pub to: Option<MountAt>,
    /// Left out: as the pipe has it.
    #[serde(default)]
    pub allowed_angle: Option<ValueInput>,
    /// Modeled Threads; left out: as the component has it.
    #[serde(default)]
    pub modeled_threads: Option<bool>,
}

/// Where a pipe that runs to an end or a face ends: what it runs to, how
/// far the two joints' depths make it longer (or shorter) than the way
/// between them, and its length.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub to: BoundTo,
    pub add: f64,
    pub length: f64,
    /// The end it runs to; None for a face.
    pub end: Option<Box<PlacedEnd>>,
    /// Laid straight to an end that may be aside; None: along the axis of
    /// the end it starts on.
    pub aslant: Option<Aslant>,
}

/// A pipe laid straight between two ends: how far the far one is off the
/// axis of the one it starts on, mm, the angles in its two joints and the one
/// allowed in each, radians.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aslant {
    pub aside: f64,
    pub angles: [f64; 2],
    pub limit: f64,
}

/// A chosen component as an insert takes it ([`PipingPlan::insert`]).
#[derive(Debug, Clone)]
pub struct PipingInsert {
    pub part: LibraryPart,
    pub parameters: BTreeMap<String, ValueInput>,
    pub mount: Option<MountInput>,
}

/// What the choices and the pick come to: the panel's state and what
/// `build_piping` does.
#[derive(Debug, Clone)]
pub struct PipingPlan {
    pub chosen: Chosen,
    pub target: Option<EndPick>,
    /// The field for the distance of the two ends, its default, and its
    /// value now.
    pub depth: Option<EndDepth>,
    pub depth_now: Option<f64>,
    /// The step of the angle and its fine one, radians.
    pub steps: (f64, f64),
    /// Where 0° is on the target, radians.
    pub base: f64,
    /// The angle now, from there.
    pub rotate: f64,
    pub run: Option<Run>,
    /// The target's frame in the active component, when there is one, and
    /// how far off it along its z the placed end is.
    pub at: Option<Transform>,
    pub off: f64,
    /// A pipe's length, mm, when it is given.
    pub length: Option<f64>,
    /// The Allowed Angle of a pipe on a target and what it is unless it is
    /// said, radians.
    pub allowed: Option<(f64, f64)>,
    /// Whether its threads are modeled; None for a component without
    /// threads to model.
    pub modeled_threads: Option<bool>,
    /// Why it cannot be placed, in words.
    pub problem: Option<String>,
    /// The pick as an insert's mount takes it: an end by its own frame.
    pub place: Option<MountAt>,
    /// The joint's own values.
    pub(crate) angle: Option<ValueInput>,
    pub(crate) offset: Option<ValueInput>,
    pub(crate) gap: Option<ValueInput>,
}

impl PipingPlan {
    /// The component as `insert_component` and `mount_preview` take it: the
    /// library component, its options and, on a target, its mount; None
    /// when no component is chosen or its library is not on this computer.
    pub fn insert(&self) -> Option<PipingInsert> {
        let picked = self.chosen.picked.as_ref()?;
        if picked.offered.is_some() {
            return None;
        }
        Some(PipingInsert {
            part: Self::part(picked, &self.chosen.choice),
            parameters: Self::parameters(picked, self.length.map(ValueInput::Number)),
            mount: self.place.as_ref().map(|at| MountInput {
                frame: Some(picked.end_name().to_owned()),
                at: at.clone(),
                rotate: self.angle.clone(),
                offset: self.offset.clone(),
                gap: self.gap.clone(),
                flip: false,
                size: None,
                frame_choice: None,
                size_kept: Vec::new(),
                aim: self.aim(),
            }),
        })
    }

    /// What the pipe's joint is aimed at: the end it is laid to.
    fn aim(&self) -> Option<MountAim> {
        let run = self.run.as_ref()?;
        Some(MountAim {
            occurrence: path_text(&run.to.occurrence.0),
            geometry: run.to.geometry.clone(),
            limit: run.aslant?.limit,
        })
    }

    /// The library component to insert.
    pub(crate) fn part(picked: &Picked, choice: &PipingChoice) -> LibraryPart {
        LibraryPart {
            library: picked.library.clone(),
            url: picked.url.clone(),
            rev: picked.rev.clone(),
            component: picked.component.clone(),
            config: picked.size.config.clone(),
            standard: choice.standard.clone().unwrap_or_default(),
            part: None,
        }
    }

    /// Its options, a pipe's length `length` among them.
    pub(crate) fn parameters(
        picked: &Picked,
        length: Option<ValueInput>,
    ) -> BTreeMap<String, ValueInput> {
        let mut out: BTreeMap<String, ValueInput> = picked
            .size
            .values
            .iter()
            .map(|(name, value)| (name.clone(), ValueInput::Name(value.clone())))
            .collect();
        if let (Some(cut), Some(length)) = (&picked.length, length) {
            out.insert(cut.parameter.clone(), length);
        }
        out
    }
}

/// A component `build_piping` made beside the one placed (the matching
/// flange, the gasket, a bolt, a nut).
#[derive(Debug, Clone, PartialEq)]
pub struct SetItem {
    pub role: &'static str,
    pub component: ComponentUid,
    pub occurrence: OccurrenceUid,
}

/// The next free end: the occurrences from the active component to it, and
/// its frame.
pub type NextEnd = (Vec<OccurrenceUid>, String);

/// What `build_piping` made.
#[derive(Debug, Clone, PartialEq)]
pub struct PipingPlaced {
    pub component: ComponentUid,
    pub occurrence: OccurrenceUid,
    pub joint: Option<FeatureUid>,
    /// The bound length of a pipe that runs to an end or a face.
    pub run: Option<FeatureUid>,
    pub set: Vec<SetItem>,
    pub welds: Vec<FeatureUid>,
    /// What of a flange set no library has, each in words.
    pub left_out: Vec<String>,
    /// That another component was placed than the one asked for
    /// ([`Chosen::replaced`]).
    pub instead: Option<String>,
    pub notes: Vec<FitNote>,
    pub next: Option<NextEnd>,
}

/// What `build_piping_edit` changed.
#[derive(Debug, Clone, PartialEq)]
pub struct PipingEdited {
    pub component: ComponentUid,
    pub occurrence: OccurrenceUid,
    /// The ends whose components no longer fit, each with the reason; they
    /// stay joined.
    pub misfits: Vec<(String, String)>,
    /// The weld seams that can no longer be made, each in words with its
    /// name.
    pub seams: Vec<String>,
    pub notes: Vec<FitNote>,
}

/// A placed piping component as the panel shows it for an edit.
#[derive(Debug, Clone, PartialEq)]
pub struct PipingNow {
    pub occurrence: OccurrenceUid,
    pub component: ComponentUid,
    pub shape: PipeShape,
    pub choice: PipingChoice,
    /// The joint it was placed by; None for one that stands by itself.
    pub joint: Option<FeatureUid>,
    /// Radians, from where 0° is.
    pub rotate: f64,
    /// None: the components' own depth.
    pub depth: Option<f64>,
    pub length: Option<f64>,
    /// What a pipe runs to.
    pub to: Option<BoundTo>,
    /// The Allowed Angle of one that runs to an end, radians.
    pub allowed_angle: Option<f64>,
    /// Its threads are modeled.
    pub modeled_threads: bool,
}

/// The joint a placed component was placed by, and what it is on.
#[derive(Debug, Clone)]
struct Connection {
    joint: FeatureUid,
    def: JointDef,
    /// Its own end.
    end: PlacedEnd,
}

/// The document's piping methods, as an extension trait (mitcad#777).
pub trait PipingBuild<K: Kernel> {
    /// What the choices come to with the pick, for the panel; nothing
    /// changes.
    fn plan_piping(&self, input: &PipingInput) -> Result<PipingPlan, ModelError>;

    /// Places the component the choices come to, in one undo step.
    fn piping_place(&mut self, input: &PipingInput) -> Result<PipingPlaced, ModelError>;

    /// A placed component as the panel shows it.
    fn piping_now(&self, occurrence: &str) -> Result<PipingNow, ModelError>;

    /// What the choices of an edit come to, for the panel.
    fn plan_piping_edit(&self, input: &PipingEdit) -> Result<PipingPlan, ModelError>;

    /// Changes a placed component, in one undo step.
    fn piping_edit(&mut self, input: &PipingEdit) -> Result<PipingEdited, ModelError>;
}

/// Where 0° is on a target frame `at` in the active component: the angle
/// about its z that turns its x axis along an axis of the component, up
/// for a level line and along X for an upright one. Where the line runs
/// along no axis it is the target's own x.
pub fn base_angle(at: &Transform) -> f64 {
    let [_, x, y, z] = frame_parts(at);
    let Some(axis) = (0..3).find(|i| z[*i].abs() > 1.0 - 1e-9) else {
        return 0.0;
    };
    let up = if axis == 2 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };
    dot(up, y).atan2(dot(up, x))
}

/// An angle in (-180°, 180°].
fn turned(angle: f64) -> f64 {
    let whole = std::f64::consts::TAU;
    let rest = angle.rem_euclid(whole);
    if rest > whole / 2.0 + 1e-12 {
        rest - whole
    } else {
        rest
    }
}

/// The path text of `insert_component`'s mounts and joints.
pub(crate) fn path_text(path: &[OccurrenceUid]) -> String {
    path.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("/")
}

/// A pick that is the end `frame` at `path`.
pub(crate) fn at_end(path: &[OccurrenceUid], feature: FeatureUid) -> MountAt {
    MountAt {
        occurrence: path_text(path),
        geometry: Some(GeomRef::Datum(feature)),
        frame: None,
        point: None,
        toward: None,
    }
}

/// How far a joint puts the placed end `own` off the end `other` along the
/// other's z: its depth `value` (None: the default), a thread's from its
/// shoulder and rim.
fn end_offset(own: &MountSpec, other: &MountSpec, value: Option<f64>) -> f64 {
    let (Some(a), Some(b)) = (PipeEnd::of(own), PipeEnd::of(other)) else {
        return 0.0;
    };
    let by = depth(&a, &b);
    if by.kind == DepthKind::Gap {
        let ends = (
            ThreadedEnd::of(own, Transform::IDENTITY),
            ThreadedEnd::of(other, Transform::IDENTITY),
        );
        let (Some(a), Some(b)) = ends else {
            return 0.0;
        };
        let at = Transform::IDENTITY;
        return seat((&a, &at), (&b, &at), true, value, 0.0).map_or(0.0, |s| s.shift);
    }
    by.kind.offset(value.unwrap_or(by.default))
}

/// A depth as the joint's Z Offset, or a thread's Gap.
fn joint_depth(
    kind: DepthKind,
    default: f64,
    given: Option<&ValueInput>,
) -> (Option<ValueInput>, Option<ValueInput>) {
    if kind == DepthKind::Gap {
        return (None, given.cloned());
    }
    let offset = match given {
        None => ValueInput::Number(kind.offset(default)),
        Some(ValueInput::Number(value)) => ValueInput::Number(kind.offset(*value)),
        Some(ValueInput::Name(text)) if kind.offset(1.0) < 0.0 => {
            ValueInput::Name(format!("-({text})"))
        }
        Some(value) => value.clone(),
    };
    let zero = matches!(offset, ValueInput::Number(n) if n.abs() < 1e-12);
    ((!zero).then_some(offset), None)
}

/// The planning's own methods of the document.
trait PipingCrateOps<K: Kernel> {
    fn choice_target(&self, pick: &EndPick, parts: &[&PipingPart]) -> Target;
    /// What a click is for a component to place, and the pick as its mount
    /// takes it: an end's own frame, and at a round end of an ordinary body
    /// the side that is meant ([`side_meant`]).
    fn piping_pick(&self, at: &MountAt) -> Result<(EndPick, MountAt), ModelError>;
    fn plan_on(&self, on: PlanOn<'_>) -> Result<PipingPlan, ModelError>;
    fn run_from(
        &self,
        start: (&Transform, f64),
        picked: &Picked,
        to: &MountAt,
        now: Option<&BoundTo>,
        allowed: f64,
    ) -> Result<Run, ModelError>;
    fn run_def(
        &self,
        run: &Run,
        start: &JointOrigin,
    ) -> Result<BoundLengthDef<ValueInput>, ModelError>;
    fn connection(&self, path: &[OccurrenceUid]) -> Option<Connection>;
    fn run_of(&self, component: ComponentUid) -> Option<(FeatureUid, BoundTo)>;
    fn change_component(
        &mut self,
        now: &PipingNow,
        placed: &PlacedPiping,
        picked: &Picked,
        choice: &PipingChoice,
        length: Option<ValueInput>,
        modeled_threads: bool,
    ) -> Result<ComponentUid, ModelError>;
    fn rejoin(
        &mut self,
        now: &PipingNow,
        plan: &PipingPlan,
        picked: &Picked,
        others: &[OtherJoint],
    ) -> Result<Vec<(String, String)>, ModelError>;
    fn other_joints(&self, now: &PipingNow) -> Vec<OtherJoint>;
}

/// A joint between a placed component and what is joined to it, other than
/// the one it was placed by.
#[derive(Debug, Clone)]
struct OtherJoint {
    joint: FeatureUid,
    /// The placed component is its side b.
    side_b: bool,
    /// The component's own end there, as it was.
    own: MountSpec,
    /// The other component's end, and that component's name.
    other: Option<MountSpec>,
    name: String,
    /// The two ends stood at their own depth.
    default: bool,
}

/// What a plan is made of: the panel's fields, the pick read, where the
/// component is joined, and its frame in the active component.
struct PlanOn<'a> {
    /// The component is there and is changed.
    edit: bool,
    choice: &'a PipingChoice,
    rotate: Option<&'a ValueInput>,
    depth: Option<&'a ValueInput>,
    length: Option<&'a ValueInput>,
    to: Option<&'a MountAt>,
    allowed_angle: Option<&'a ValueInput>,
    modeled_threads: bool,
    pick: Option<EndPick>,
    /// The pick as an insert's mount takes it (placing).
    at: Option<&'a MountAt>,
    /// The joint's target and what a thread adds to its offset on an
    /// ordinary body (an edit).
    joined: Option<(JointOrigin, f64)>,
    /// What an edited pipe runs to now.
    now: Option<&'a BoundTo>,
}

impl<K: Kernel> PipingCrateOps<K> for Document<K> {
    fn choice_target(&self, pick: &EndPick, parts: &[&PipingPart]) -> Target {
        match pick {
            EndPick::End(placed) => match placed.end() {
                Some(end) => Target::End {
                    end: Box::new(end),
                    material: self.end_piping(placed).map(|p| p.material).or_else(|| {
                        // Placed as it is, without options: what its library
                        // says of the row it was placed in.
                        let of = self.end_library(placed)?;
                        let part = parts
                            .iter()
                            .find(|p| p.library == of.library && p.component == of.component)?;
                        let size = part.sizes.iter().find(|s| s.config == of.config)?;
                        Some(size.material.clone())
                    }),
                },
                None => Target::Flat,
            },
            EndPick::Round {
                side,
                diameter,
                thread,
            } => Target::Round {
                side: *side,
                diameter: *diameter,
                thread: thread.clone(),
            },
            EndPick::Flat => Target::Flat,
        }
    }

    fn piping_pick(&self, at: &MountAt) -> Result<(EndPick, MountAt), ModelError> {
        let pick = self.picked_end(at)?;
        // (The outside clicked is the outside meant.)
        let asks = match &pick {
            EndPick::End(end) => return Ok((pick.clone(), at_end(&end.path, end.feature))),
            EndPick::Round { side, .. } => *side == MountThreadSide::Inside,
            EndPick::Flat => true,
        };
        let as_picked = (pick, at.clone());
        let Some(sides) = asks.then(|| self.end_sides(at)).flatten() else {
            return Ok(as_picked);
        };
        let read = |at: &MountAt, wanted: MountThreadSide| {
            self.picked_end(at)
                .ok()
                .filter(|pick| matches!(pick, EndPick::Round { side, .. } if *side == wanted))
        };
        let (Some(hole), Some(outside)) = (
            read(&sides.hole, MountThreadSide::Inside),
            read(&sides.outside, MountThreadSide::Outside),
        ) else {
            return Ok(as_picked);
        };
        let lists = match self.link_resolver() {
            Some(resolver) => resolver.piping_parts().map_err(refuse)?,
            None => Vec::new(),
        };
        let parts: Vec<&PipingPart> = lists.iter().flat_map(|list| list.iter()).collect();
        let meant = side_meant(
            &parts,
            &self.choice_target(&hole, &parts),
            &self.choice_target(&outside, &parts),
            sides.hole_first,
        );
        Ok(match meant {
            // (A click on the hole itself stays as it is.)
            Some(true) if matches!(as_picked.0, EndPick::Flat) => (hole, sides.hole),
            Some(false) => (outside, sides.outside),
            _ => as_picked,
        })
    }

    fn plan_on(&self, on: PlanOn<'_>) -> Result<PipingPlan, ModelError> {
        let lists = match self.link_resolver() {
            Some(resolver) => resolver.piping_parts().map_err(refuse)?,
            None => Vec::new(),
        };
        let parts: Vec<&PipingPart> = lists.iter().flat_map(|list| list.iter()).collect();
        let target = on
            .pick
            .as_ref()
            .map(|pick| self.choice_target(pick, &parts));
        let chosen = if on.edit {
            choose_for_edit(&parts, on.choice, target.as_ref())
        } else {
            choose(&parts, on.choice, target.as_ref())
        };
        let mut plan = PipingPlan {
            target: on.pick.clone(),
            depth: None,
            depth_now: None,
            steps: (std::f64::consts::TAU / 8.0, std::f64::consts::TAU / 72.0),
            base: 0.0,
            rotate: match on.rotate {
                Some(value) => value_in(self, value, Unit::DEG)?,
                None => 0.0,
            },
            run: None,
            at: None,
            off: 0.0,
            length: match on.length {
                Some(value) => Some(value_in(self, value, Unit::MM)?),
                None => None,
            },
            allowed: None,
            modeled_threads: (chosen.picked.as_ref())
                .filter(|picked| picked.threads)
                .map(|_| on.modeled_threads),
            problem: chosen.problem.map(|why| why.text().to_owned()),
            place: on.at.cloned(),
            angle: None,
            offset: None,
            gap: None,
            chosen,
        };
        let Some(picked) = plan.chosen.picked.clone() else {
            return Ok(plan);
        };
        let Some(own) = picked.pipe_end() else {
            return Ok(plan);
        };
        let problem = |plan: &mut PipingPlan, text: &str| {
            plan.problem.get_or_insert_with(|| text.to_owned());
        };

        // The distance of the two ends.
        let other = target.as_ref().and_then(Target::end);
        let by = match (&on.pick, other) {
            (_, Some(other)) => Some(depth(&own, other)),
            (Some(EndPick::Flat), _) => Some(body_depth(&own, true)),
            (Some(_), _) => Some(body_depth(&own, false)),
            (None, _) => None,
        };
        // On a gasket a flange lies flat: the gasket is the distance.
        let on_gasket = matches!(&on.pick, Some(EndPick::End(end)) if self.is_gasket(end));
        let by = by.map(|by| EndDepth {
            default: if on_gasket { 0.0 } else { by.default },
            ..by
        });
        plan.steps = angle_steps(&own, other);
        if let Some(by) = by {
            let given = on
                .depth
                .map(|value| value_in(self, value, Unit::MM))
                .transpose()?;
            let flat = matches!(on.pick, Some(EndPick::Flat));
            if given.is_some_and(|value| value < 0.0 || !value.is_finite()) {
                problem(
                    &mut plan,
                    "The distance between the two ends is zero or more.",
                );
            }
            plan.depth = Some(by);
            plan.depth_now = Some(given.unwrap_or(by.default));
            (plan.offset, plan.gap) = if flat && by.kind == DepthKind::Gap {
                // A thread's end on a flat face stands off it by its gap.
                (on.depth.cloned(), None)
            } else {
                joint_depth(by.kind, by.default, on.depth)
            };
        }

        // The angle: from an axis of the component, or in whole bolt holes.
        let flanges = own.joint() == PortJoint::Flange
            && other.is_some_and(|end| end.joint() == PortJoint::Flange);
        let at = match (&on.pick, &on.joined, on.at) {
            (Some(EndPick::End(end)), _, _) => Some(end.at),
            (_, Some((joined, _)), _) => {
                let local = joint_origin_frame(&mut self.resolver(), joined).map_err(refuse)?;
                Some(self.path_transform(&joined.occurrence.0).after(&local))
            }
            _ => None,
        };
        // (On an ordinary body the frame is the mount's to work out.)
        let mount = |plan: &PipingPlan, at: &MountAt| MountInput {
            frame: Some(picked.end_name().to_owned()),
            at: at.clone(),
            rotate: plan.angle.clone(),
            offset: plan.offset.clone(),
            gap: plan.gap.clone(),
            flip: false,
            size: None,
            frame_choice: None,
            size_kept: Vec::new(),
            aim: None,
        };
        let seated = match (on.at, at) {
            // (A library that is not on this computer has no design to ask.)
            (Some(place), None) if plan.problem.is_none() && picked.offered.is_none() => {
                let part = PipingPlan::part(&picked, &plan.chosen.choice);
                let parameters = PipingPlan::parameters(&picked, None);
                let options = MountOptions {
                    parameters: &parameters,
                    config: None,
                };
                let found = self.mount_preview(
                    MountSource::Library(&part),
                    Some(options),
                    Some(&mount(&plan, place)),
                    false,
                    false,
                )?;
                match found.plan {
                    Some(Ok(found)) => Some(found),
                    Some(Err(why)) => {
                        problem(&mut plan, &why);
                        None
                    }
                    None => None,
                }
            }
            _ => None,
        };
        let at = at.or(seated.as_ref().map(|found| found.at));
        plan.base = match &at {
            Some(at) if !flanges => base_angle(at),
            _ => 0.0,
        };
        let kept = kept_angle(&own, other, plan.rotate);
        let snapped = (kept - plan.rotate).abs() > 1e-9;
        plan.rotate = kept;
        plan.angle = match on.rotate {
            Some(ValueInput::Name(text)) if !snapped => {
                Some(ValueInput::Name(if plan.base.abs() < 1e-12 {
                    text.clone()
                } else {
                    format!("{} deg + ({text})", plan.base.to_degrees())
                }))
            }
            _ => {
                let angle = turned(plan.base + kept);
                (angle.abs() > 1e-12).then_some(ValueInput::Number(angle))
            }
        };

        // How far off the target's frame the placed end is.
        plan.at = at;
        plan.off = match &on.pick {
            Some(EndPick::End(end)) => {
                end_offset(&picked.size.ends[picked.end].0, &end.spec, plan.depth_now)
            }
            Some(_) => {
                let offset = match &plan.offset {
                    Some(value) => value_in(self, value, Unit::MM)?,
                    None => 0.0,
                };
                let shift = match (&seated, &on.joined) {
                    (Some(found), _) => found.seat.as_ref().map_or(0.0, |s| s.shift),
                    (None, Some((_, shift))) => *shift,
                    _ => 0.0,
                };
                offset + shift
            }
            None => 0.0,
        };

        // A pipe's length.
        if picked.size.shape == PipeShape::Pipe
            && let Some(cut) = &picked.length
        {
            let ends = picked.size.ends.iter();
            let ends = ends.filter_map(|end| PipeEnd::of(&end.0).map(|end| end.joint()));
            let default = allowed_angle(ends.chain(other.map(PipeEnd::joint)));
            let allowed = match on.allowed_angle {
                Some(value) => value_in(self, value, Unit::DEG)?,
                None => default,
            };
            if !(0.0..=MOST).contains(&allowed) {
                problem(&mut plan, "The allowed angle is from 0° to 10°.");
            }
            plan.allowed = on.pick.is_some().then_some((allowed, default));
            if let (Some(to), None) = (on.to, &plan.problem) {
                match at {
                    None => problem(&mut plan, "Select where the pipe starts first."),
                    Some(at) => {
                        match self.run_from((&at, plan.off), &picked, to, on.now, allowed) {
                            Ok(run) => {
                                plan.length = Some(run.length);
                                plan.run = Some(run);
                            }
                            Err(ModelError::Invalid(why)) => problem(&mut plan, &why),
                            Err(e) => return Err(e),
                        }
                    }
                }
            }
            if let Some(length) = plan.length {
                let shown = |value: f64| format!("{}", (value * 1000.0).round() / 1000.0);
                let short = cut.min.filter(|min| length < min - 1e-6);
                let long = cut.max.filter(|max| length > max + 1e-6);
                if !(length.is_finite() && length > 1e-6) {
                    problem(&mut plan, "The pipe's length is more than zero.");
                } else if let Some(min) = short {
                    problem(
                        &mut plan,
                        &format!("This pipe is not made shorter than {} mm.", shown(min)),
                    );
                } else if let Some(max) = long {
                    problem(
                        &mut plan,
                        &format!("This pipe is not made longer than {} mm.", shown(max)),
                    );
                }
            }
        } else {
            plan.length = None;
        }
        Ok(plan)
    }

    /// Where a pipe from `start` (the frame it is joined to and how far its
    /// end is off it) runs to: the end picked, facing it, on its axis or as
    /// far aside as `allowed` lets the pipe stand aslant in its joints, or
    /// where its axis meets the face picked. `now` is what an edited pipe
    /// runs to already, whose end is taken by the pipe itself.
    fn run_from(
        &self,
        (at, off): (&Transform, f64),
        picked: &Picked,
        to: &MountAt,
        now: Option<&BoundTo>,
        allowed: f64,
    ) -> Result<Run, ModelError> {
        let [from, _, _, along] = frame_parts(at);
        let along = unit(along).ok_or_else(|| refuse("the pipe has no direction"))?;
        match self.picked_end(to)? {
            EndPick::End(end) => {
                let own = now.is_some_and(|now| {
                    now.occurrence.0 == end.path && now.geometry == GeomRef::Datum(end.feature)
                });
                if !end.free && !own {
                    return Err(refuse(JOINED));
                }
                let [place, _, _, out] = frame_parts(&end.at);
                let way = sub(place, from);
                let length = dot(way, along);
                let aside = sub(way, along.map(|v| v * length));
                let off_axis = dot(aside, aside).sqrt();
                let turn = [out[0] + along[0], out[1] + along[1], out[2] + along[2]];
                let turn = dot(turn, turn).sqrt();
                let apart = || {
                    refuse(
                        "The two ends are not on one axis facing each other, so a straight pipe \
                         does not run from one to the other.",
                    )
                };
                let (length, aslant) = if allowed <= 0.0 {
                    if off_axis > ON_AXIS || turn > IN_LINE {
                        return Err(apart());
                    }
                    (length, None)
                } else {
                    // Straight from one end to the other, each joint taking
                    // its angle.
                    let (whole, _, angles) = straight_way(at, &end.at).ok_or_else(apart)?;
                    let widest = angles[0].max(angles[1]);
                    // (Ends that do not face each other are not brought
                    // together by moving one aside.)
                    if length <= 0.0 || turn > 2.0 * allowed + IN_LINE {
                        return Err(apart());
                    }
                    if widest > allowed + IN_LINE {
                        return Err(refuse(too_far_aside(off_axis, aside, widest, allowed)));
                    }
                    let aslant = Aslant {
                        aside: off_axis,
                        angles,
                        limit: allowed,
                    };
                    (whole, Some(aslant))
                };
                let far = picked
                    .size
                    .ends
                    .iter()
                    .enumerate()
                    .find(|(k, _)| *k != picked.end)
                    .map(|(_, end)| &end.0)
                    .ok_or_else(|| refuse("The pipe has no other end."))?;
                if let (Some(a), Some(b)) = (PipeEnd::of(far), end.end()) {
                    fit(&a, &b).map_err(|why| refuse(why.text()))?;
                }
                let add = -(off + end_offset(far, &end.spec, None));
                let length = length + add;
                if length <= 1e-6 {
                    return Err(refuse("There is no room for a pipe between the two ends."));
                }
                Ok(Run {
                    to: BoundTo {
                        occurrence: OccurrencePath(end.path.clone()),
                        geometry: GeomRef::Datum(end.feature),
                    },
                    add,
                    length,
                    end: Some(end),
                    aslant,
                })
            }
            EndPick::Flat => {
                let a = self.assembly();
                let path = find_path_from(a, a.active, &to.occurrence)
                    .ok_or_else(|| refuse("The face's component is not in this design."))?;
                let geometry = to.geometry.clone().ok_or_else(|| {
                    refuse("Select the end of a piping component or a flat face.")
                })?;
                let placement = self.path_transform(&path);
                let add = -off;
                let length = measure_bound_length(
                    &mut self.resolver(),
                    from,
                    along,
                    &geometry,
                    placement,
                    &[],
                    BoundMode::ToFace,
                    add,
                )
                .map_err(|_| refuse("The pipe does not meet this face."))?;
                if length <= 1e-6 {
                    return Err(refuse("The pipe does not meet this face."));
                }
                Ok(Run {
                    to: BoundTo {
                        occurrence: OccurrencePath(path),
                        geometry,
                    },
                    add,
                    length,
                    end: None,
                    aslant: None,
                })
            }
            EndPick::Round { .. } => Err(refuse(
                "Select the end of a piping component or a flat face.",
            )),
        }
    }

    /// The bound length of a pipe that starts on the joint's target `start`.
    fn run_def(
        &self,
        run: &Run,
        start: &JointOrigin,
    ) -> Result<BoundLengthDef<ValueInput>, ModelError> {
        let mut resolver = self.resolver();
        let plain = origin_frame(&mut resolver, &start.geometry).map_err(refuse)?;
        let whole = joint_origin_frame(&mut resolver, start).map_err(refuse)?;
        let turned = crate::geometry::inverse(&plain).after(&whole);
        let [place, _, _, along] = frame_parts(&turned);
        let shift = [ShiftAxis::X, ShiftAxis::Y, ShiftAxis::Z]
            .into_iter()
            .zip(place)
            .filter(|(_, by)| by.abs() > 1e-9)
            .map(|(axis, by)| (axis, ValueInput::Number(by)))
            .collect();
        let straight = along[2] > 1.0 - 1e-12;
        Ok(BoundLengthDef {
            parameter: ValueInput::Number(run.length),
            from: BoundFrom {
                occurrence: start.occurrence.clone(),
                geometry: start.geometry.clone(),
                shift,
            },
            direction: if straight || run.aslant.is_some() {
                RayDirection::default()
            } else {
                RayDirection::Vector(along)
            },
            to: run.to.clone(),
            mode: match run.aslant {
                Some(_) => BoundMode::ToOrigin,
                None => BoundMode::ToFace,
            },
            add: (run.add.abs() > 1e-12).then_some(ValueInput::Number(run.add)),
        })
    }

    /// The joint that places the component at `path`: the last one whose
    /// side a is one of its pipe ends.
    fn connection(&self, path: &[OccurrenceUid]) -> Option<Connection> {
        let ends = self.placed_ends();
        let host = self.assembly().active;
        let mut found = None;
        for entry in self.features() {
            let FeatureDef::Joint(def) = &entry.def else {
                continue;
            };
            if entry.component != host || entry.suppressed || !def.a.occurrence.0.starts_with(path)
            {
                continue;
            }
            let own = ends.iter().find(|end| {
                end.path == def.a.occurrence.0 && def.a.geometry == GeomRef::Datum(end.feature)
            });
            if let Some(end) = own {
                found = Some(Connection {
                    joint: entry.uid,
                    def: def.clone(),
                    end: end.clone(),
                });
            }
        }
        found
    }

    /// The bound length a pipe's component has its length from.
    fn run_of(&self, component: ComponentUid) -> Option<(FeatureUid, BoundTo)> {
        let part = self.component_options(component)?.part;
        let FeatureDef::DerivedPart(def) = &self.feature(part)?.def else {
            return None;
        };
        self.features().find_map(|entry| match &entry.def {
            FeatureDef::BoundLength(bound)
                if def.parameters.values().any(|id| *id == bound.parameter) =>
            {
                Some((entry.uid, bound.to.clone()))
            }
            _ => None,
        })
    }

    fn change_component(
        &mut self,
        now: &PipingNow,
        placed: &PlacedPiping,
        picked: &Picked,
        choice: &PipingChoice,
        length: Option<ValueInput>,
        modeled_threads: bool,
    ) -> Result<ComponentUid, ModelError> {
        let same = placed.library.library == picked.library
            && placed.library.component == picked.component;
        if !same {
            let replaced = self.replace_component(&ReplaceOptions {
                occurrence: now.occurrence,
                all: false,
                with: ReplaceWith::Library {
                    part: PipingPlan::part(picked, choice),
                    link: true,
                },
                base: None,
                name: None,
                parameters: Some(PipingPlan::parameters(picked, length)),
                config: None,
                own_values: false,
                modeled_threads,
            })?;
            return Ok(replaced.component);
        }
        let size_same =
            placed.config == picked.size.config && placed.options == picked.size.options;
        let length_same = match (&length, now.length, &now.to) {
            (Some(ValueInput::Number(new)), Some(old), None) => (new - old).abs() < 1e-9,
            (None, ..) => true,
            _ => false,
        };
        let threads = (modeled_threads != now.modeled_threads).then_some(modeled_threads);
        if size_same && length_same && threads.is_none() {
            return Ok(now.component);
        }
        let mut parameters: BTreeMap<String, Option<ValueInput>> = BTreeMap::new();
        for (name, value) in PipingPlan::parameters(picked, length) {
            parameters.insert(name, Some(value));
        }
        let changed = self.set_component_parameters(&OptionsChange {
            component: now.component,
            parameters,
            config: picked.size.config.clone(),
            occurrence: Some(now.occurrence),
            modeled_threads: threads,
        })?;
        Ok(changed.component)
    }

    fn other_joints(&self, now: &PipingNow) -> Vec<OtherJoint> {
        let ends = self.placed_ends();
        let host = self.assembly().active;
        let end_at = |origin: &JointOrigin| {
            ends.iter().find(|end| {
                end.path == origin.occurrence.0 && origin.geometry == GeomRef::Datum(end.feature)
            })
        };
        let params = self.parameters();
        let mut out = Vec::new();
        for entry in self.features() {
            let FeatureDef::Joint(def) = &entry.def else {
                continue;
            };
            if entry.component != host || entry.suppressed || Some(entry.uid) == now.joint {
                continue;
            }
            for (side_b, origin, across) in [(false, &def.a, &def.b), (true, &def.b, &def.a)] {
                if origin.occurrence.0.first() != Some(&now.occurrence) {
                    continue;
                }
                let Some(own) = end_at(origin) else {
                    continue;
                };
                let other = end_at(across).map(|end| end.spec.clone());
                let default = other.as_ref().is_some_and(|other| {
                    let offset = def.offset.and_then(|id| params.value(id)).unwrap_or(0.0);
                    let (Some(a), Some(b)) = (PipeEnd::of(&own.spec), PipeEnd::of(other)) else {
                        return false;
                    };
                    let by = depth(&a, &b);
                    by.kind == DepthKind::Gap || (by.kind.offset(by.default) - offset).abs() < 1e-6
                });
                out.push(OtherJoint {
                    joint: entry.uid,
                    side_b,
                    own: own.spec.clone(),
                    other,
                    name: self.assembly().path_name(&across.occurrence.0),
                    default,
                });
            }
        }
        out
    }

    /// Puts the joints of a changed component on its ends as they are now:
    /// the one it was placed by on the end chosen, the others on theirs, or
    /// on the end the chosen one left. The ends that no longer fit are
    /// told, and stay joined.
    fn rejoin(
        &mut self,
        now: &PipingNow,
        plan: &PipingPlan,
        picked: &Picked,
        others: &[OtherJoint],
    ) -> Result<Vec<(String, String)>, ModelError> {
        let ends: Vec<PlacedEnd> = self
            .placed_ends()
            .into_iter()
            .filter(|end| end.path.first() == Some(&now.occurrence))
            .collect();
        let named = |name: &str| ends.iter().position(|end| end.spec.name == name);
        let connected = now.joint.and_then(|_| named(picked.end_name()));
        let mut taken: Vec<usize> = connected.into_iter().collect();
        // Those whose end is still there first, then the ends left.
        let mut of: Vec<Option<usize>> = Vec::with_capacity(others.len());
        for joint in others {
            let own = named(&joint.own.name).filter(|k| !taken.contains(k));
            taken.extend(own);
            of.push(own);
        }
        for own in &mut of {
            if own.is_none() {
                *own = (0..ends.len()).find(|k| !taken.contains(k));
                taken.extend(*own);
            }
        }
        let mut misfits = Vec::new();
        let mut edits: Vec<(FeatureUid, FeatureDef<ValueInput>)> = Vec::new();
        let params = self.parameters();
        let joint_input = |uid: FeatureUid| match self.feature(uid).map(|entry| &entry.def) {
            Some(def @ FeatureDef::Joint(_)) => match as_input(def, params) {
                FeatureDef::Joint(joint) => Some(joint),
                _ => None,
            },
            _ => None,
        };
        if let (Some(uid), Some(k)) = (now.joint, connected)
            && let Some(mut joint) = joint_input(uid)
        {
            joint.a.occurrence = OccurrencePath(ends[k].path.clone());
            joint.a.geometry = GeomRef::Datum(ends[k].feature);
            joint.angle = plan.angle.clone();
            joint.offset = plan.offset.clone();
            joint.gap = plan.gap.clone();
            joint.aim = plan.run.as_ref().and_then(|run| {
                Some(JointAim {
                    to: JointOrigin {
                        occurrence: run.to.occurrence.clone(),
                        geometry: run.to.geometry.clone(),
                        direction: None,
                        frame_override: None,
                    },
                    limit: run.aslant?.limit,
                })
            });
            edits.push((uid, FeatureDef::Joint(joint)));
        }
        for (other, own) in others.iter().zip(&of) {
            let Some(own) = own.map(|k| &ends[k]) else {
                misfits.push((
                    other.name.clone(),
                    "The component has no end left for it.".to_owned(),
                ));
                continue;
            };
            let Some(mut joint) = joint_input(other.joint) else {
                continue;
            };
            let side = if other.side_b {
                &mut joint.b
            } else {
                &mut joint.a
            };
            side.occurrence = OccurrencePath(own.path.clone());
            side.geometry = GeomRef::Datum(own.feature);
            if let Some(across) = &other.other
                && let (Some(a), Some(b)) = (own.end(), PipeEnd::of(across))
            {
                match fit(&a, &b) {
                    Err(why) => misfits.push((other.name.clone(), why.text().to_owned())),
                    Ok(_) if other.default && depth(&a, &b).kind != DepthKind::Gap => {
                        let by = depth(&a, &b);
                        joint.offset = joint_depth(by.kind, by.default, None).0;
                    }
                    Ok(_) => {}
                }
            }
            edits.push((other.joint, FeatureDef::Joint(joint)));
        }
        if !edits.is_empty() {
            self.apply(|state| {
                for (uid, def) in &edits {
                    state.edit_feature(*uid, def)?;
                }
                Ok(("Edit Piping".to_owned(), ()))
            })?;
        }
        Ok(misfits)
    }
}

/// The largest Allowed Angle, radians: past it a pipe asks for an elbow.
const MOST: f64 = std::f64::consts::PI / 18.0 + 1e-9;

/// Why a pipe is not laid to an end `off` mm off its axis, `aside` in the
/// active component: how far it is and which way, and the angle its joints
/// would take, radians.
fn too_far_aside(off: f64, aside: [f64; 3], angle: f64, allowed: f64) -> String {
    let near = |value: f64| (value * 100.0).round() / 100.0;
    let ways = ["X", "Y", "Z"].iter().zip(aside);
    let ways: Vec<String> = ways
        .filter(|(_, by)| near(*by) != 0.0)
        .map(|(axis, by)| format!("{axis} {} mm", near(by)))
        .collect();
    format!(
        "The end is {} mm off the pipe's axis ({}). A straight pipe would stand at {}° in its \
         joints, and {}° is allowed.",
        near(off),
        ways.join(", "),
        near(angle.to_degrees()),
        near(allowed.to_degrees())
    )
}

/// Why an end that has something joined to it takes nothing more.
pub(crate) const JOINED: &str = "Something is joined to this end already. Select a free end.";

/// Why a component that MitCad Cloud only offers is not placed.
const NOT_HERE: &str = "The library of this component is not on this computer. Get it first.";

/// Refuses, in words, what a plan cannot place, and a component asked for
/// that does not fit: the panel goes on with another one unless it was
/// chosen by hand, but nobody asked for that one to be placed (mitcad#7645).
fn possible(plan: &PipingPlan) -> Result<(), ModelError> {
    let asked = plan.chosen.refused.map(|why| why.text().to_owned());
    match plan.problem.clone().or(asked) {
        Some(why) => Err(refuse(why)),
        None => Ok(()),
    }
}

impl<K: Kernel> PipingBuild<K> for Document<K> {
    fn plan_piping(&self, input: &PipingInput) -> Result<PipingPlan, ModelError> {
        let (pick, at) = match &input.at {
            Some(at) => {
                let (pick, at) = self.piping_pick(at)?;
                (Some(pick), Some(at))
            }
            None => (None, None),
        };
        let taken = matches!(&pick, Some(EndPick::End(end)) if !end.free);
        let mut plan = self.plan_on(PlanOn {
            edit: false,
            choice: &input.choice,
            rotate: input.rotate.as_ref(),
            depth: input.depth.as_ref(),
            length: input.length.as_ref(),
            to: input.to.as_ref(),
            allowed_angle: input.allowed_angle.as_ref(),
            modeled_threads: input.modeled_threads,
            pick,
            at: at.as_ref(),
            joined: None,
            now: None,
        })?;
        if taken {
            plan.problem = Some(JOINED.to_owned());
        }
        Ok(plan)
    }

    fn piping_place(&mut self, input: &PipingInput) -> Result<PipingPlaced, ModelError> {
        let plan = self.plan_piping(input)?;
        possible(&plan)?;
        // (Another shape than the one asked for is not placed unasked.)
        if let Some(why) = plan.chosen.unfit {
            return Err(refuse(why.text()));
        }
        let picked = plan
            .chosen
            .picked
            .clone()
            .ok_or_else(|| refuse("No component is chosen."))?;
        if picked.offered.is_some() {
            return Err(refuse(NOT_HERE));
        }
        let at = plan.place.clone();
        let steps = self.undo_depth();
        self.taken_back_if_failed(|doc| {
            let placed = doc.place_piping(&plan, &picked, at, input)?;
            doc.merge_undo(steps, &format!("Place {}", picked.name));
            Ok(placed)
        })
    }

    fn piping_now(&self, occurrence: &str) -> Result<PipingNow, ModelError> {
        let a = self.assembly();
        let path = find_path_from(a, a.active, occurrence)
            .filter(|path| !path.is_empty())
            .ok_or_else(|| refuse("The component to edit is not in this design."))?;
        let [uid] = path.as_slice() else {
            return Err(refuse(
                "This component is inside another one. Open that component to edit it.",
            ));
        };
        let component = a
            .occurrence(*uid)
            .map(|o| o.component)
            .ok_or_else(|| refuse("The component to edit is not in this design."))?;
        let placed = self
            .placed_piping(component)
            .ok_or_else(|| refuse("This component comes from no piping library."))?;
        let connection = self.connection(&path);
        let params = self.parameters();
        let value = |id: Option<mitcad_model::ParamId>| id.and_then(|id| params.value(id));
        // (The end of a component of several, a loose flange, is in one of
        // those.)
        let own = self.placed_ends().into_iter().find(|end| {
            end.path.starts_with(&path)
                && connection
                    .as_ref()
                    .is_none_or(|c| c.end.feature == end.feature)
        });
        let mut choice = PipingChoice {
            material: Some(placed.material.clone()),
            joint: None,
            shape: Some(placed.shape),
            size: own.as_ref().map(|end| size_name_of(&end.spec)),
            component: Some(crate::piping_choice::ComponentKey {
                library: placed.library.library.clone(),
                component: placed.library.component.clone(),
            }),
            options: placed.options.clone(),
            connected_end: own.as_ref().map(|end| end.spec.name.clone()),
            ..PipingChoice::default()
        };
        choice.joint = own
            .as_ref()
            .and_then(PlacedEnd::end)
            .map(|end| crate::piping_choice::PanelJoint::of(end.joint()));
        let mut now = PipingNow {
            occurrence: *uid,
            component,
            shape: placed.shape,
            choice,
            joint: connection.as_ref().map(|c| c.joint),
            rotate: 0.0,
            depth: None,
            length: placed.length.as_ref().map(|(_, value)| *value),
            to: self.run_of(component).map(|(_, to)| to),
            allowed_angle: None,
            modeled_threads: self.state().has_modeled_threads(component),
        };
        if let Some(connection) = &connection {
            let def = &connection.def;
            // (One laid along the axis allows none.)
            let to_end = matches!(&now.to, Some(to) if matches!(to.geometry, GeomRef::Datum(uid)
                if self.placed_ends().iter().any(|end| end.feature == uid)));
            now.allowed_angle = match &def.aim {
                Some(aim) => Some(aim.limit),
                None => to_end.then_some(0.0),
            };
            let target = self.joint_target(def)?;
            let other = match &target.0 {
                EndPick::End(end) => end.end(),
                _ => None,
            };
            let end = connection.end.end();
            let flanges = [end.as_ref(), other.as_ref()]
                .iter()
                .all(|end| end.is_some_and(|end| end.joint() == PortJoint::Flange));
            let base = if flanges { 0.0 } else { base_angle(&target.1) };
            now.rotate = turned(value(def.angle).unwrap_or(0.0) - base);
            if let Some(end) = &end {
                let by = match &other {
                    Some(other) => depth(end, other),
                    None => body_depth(end, matches!(target.0, EndPick::Flat)),
                };
                let set = if by.kind == DepthKind::Gap {
                    value(def.gap)
                } else {
                    Some(by.kind.of_offset(value(def.offset).unwrap_or(0.0)))
                };
                now.depth = set.filter(|set| (set - by.default).abs() > 1e-6);
            }
        }
        Ok(now)
    }

    fn plan_piping_edit(&self, input: &PipingEdit) -> Result<PipingPlan, ModelError> {
        let now = self.piping_now(&input.occurrence)?;
        self.plan_edit(&now, input)
    }

    fn piping_edit(&mut self, input: &PipingEdit) -> Result<PipingEdited, ModelError> {
        let now = self.piping_now(&input.occurrence)?;
        let placed = self
            .placed_piping(now.component)
            .ok_or_else(|| refuse("This component comes from no piping library."))?;
        let plan = self.plan_edit(&now, input)?;
        possible(&plan)?;
        let picked = plan
            .chosen
            .picked
            .clone()
            .ok_or_else(|| refuse("No component is chosen."))?;
        if picked.offered.is_some() {
            return Err(refuse(NOT_HERE));
        }
        let name = self.assembly().occurrence_name(now.occurrence);
        let steps = self.undo_depth();
        self.taken_back_if_failed(|doc| {
            let others = doc.other_joints(&now);
            let seams = doc.seams_of(now.occurrence);
            let old_run = doc.run_of(now.component).map(|(uid, _)| uid);
            // The bound length first: the part's length is its value.
            let length = match (&plan.run, now.joint) {
                (Some(run), Some(joint)) => {
                    let start = match doc.feature(joint).map(|entry| &entry.def) {
                        Some(FeatureDef::Joint(def)) => def.b.clone(),
                        _ => return Err(refuse("The pipe is joined to nothing.")),
                    };
                    let def = FeatureDef::BoundLength(doc.run_def(run, &start)?);
                    let uid = match old_run {
                        Some(uid) => {
                            doc.edit_feature(uid, &def)?;
                            uid
                        }
                        None => {
                            let part = doc
                                .component_options(now.component)
                                .map(|o| o.part)
                                .ok_or_else(|| refuse("The pipe has no length to change."))?;
                            // The length is worked out before the pipe is
                            // made, from what is there by then.
                            let made = match &run.to.geometry {
                                GeomRef::Datum(uid) => Some(*uid),
                                GeomRef::Face { body, .. } => Some(body.feature),
                                _ => None,
                            };
                            let later = made.is_some_and(|made| {
                                doc.state().position(made) > doc.state().position(part)
                            });
                            if later {
                                return Err(refuse(
                                    "This was placed after the pipe. Place the pipe again to make \
                                     it run there.",
                                ));
                            }
                            let host = doc.assembly().active;
                            doc.apply(|state| {
                                let uid = add_feature(state, def, host)?;
                                move_before(state, uid, part);
                                Ok(("Edit Piping".to_owned(), uid))
                            })?
                        }
                    };
                    Some(doc.run_parameter(uid)?)
                }
                _ => input
                    .length
                    .clone()
                    .or_else(|| now.length.map(ValueInput::Number)),
            };
            let runs = plan.run.is_some();
            let threads = plan.modeled_threads.unwrap_or(false);
            let component =
                doc.change_component(&now, &placed, &picked, &plan.chosen.choice, length, threads)?;
            if let Some(old) = old_run
                && !runs
            {
                doc.delete_feature(old, false)?;
            }
            let misfits = doc.rejoin(&now, &plan, &picked, &others)?;
            let seams = doc.follow_seams(now.occurrence, &seams)?;
            doc.merge_undo(steps, &format!("Edit {name}"));
            Ok(PipingEdited {
                component,
                occurrence: now.occurrence,
                misfits,
                seams,
                notes: plan.chosen.notes.clone(),
            })
        })
    }
}

/// The making's own methods of the document.
trait PipingMakeOps<K: Kernel> {
    fn joint_target(&self, def: &JointDef) -> Result<(EndPick, Transform), ModelError>;
    fn plan_edit(&self, now: &PipingNow, input: &PipingEdit) -> Result<PipingPlan, ModelError>;
    fn run_parameter(&self, run: FeatureUid) -> Result<ValueInput, ModelError>;
    fn place_piping(
        &mut self,
        plan: &PipingPlan,
        picked: &Picked,
        at: Option<MountAt>,
        input: &PipingInput,
    ) -> Result<PipingPlaced, ModelError>;
}

impl<K: Kernel> PipingMakeOps<K> for Document<K> {
    /// What a joint's side b is for a pipe end, and its frame in the active
    /// component.
    fn joint_target(&self, def: &JointDef) -> Result<(EndPick, Transform), ModelError> {
        let pick = self.picked_end(&MountAt {
            occurrence: path_text(&def.b.occurrence.0),
            geometry: Some(def.b.geometry.clone()),
            frame: None,
            point: None,
            toward: None,
        })?;
        let local = joint_origin_frame(&mut self.resolver(), &def.b).map_err(refuse)?;
        Ok((pick, self.path_transform(&def.b.occurrence.0).after(&local)))
    }

    fn plan_edit(&self, now: &PipingNow, input: &PipingEdit) -> Result<PipingPlan, ModelError> {
        let connection = now.joint.and_then(|_| self.connection(&[now.occurrence]));
        let (pick, joined) = match &connection {
            Some(c) => {
                let gap = c.def.gap.and_then(|id| self.parameters().value(id));
                let shift = self
                    .thread_seat(&c.def.a, &c.def.b, c.def.flip, gap)
                    .map_or(0.0, |s| s.shift);
                let (pick, _) = self.joint_target(&c.def)?;
                (Some(pick), Some((c.def.b.clone(), shift)))
            }
            None => (None, None),
        };
        // A pipe keeps running to what it runs to until a length is typed.
        let kept = now.to.as_ref().filter(|_| input.length.is_none());
        let to = input.to.clone().or_else(|| {
            kept.map(|to| MountAt {
                occurrence: path_text(&to.occurrence.0),
                geometry: Some(to.geometry.clone()),
                frame: None,
                point: None,
                toward: None,
            })
        });
        let allowed = input
            .allowed_angle
            .clone()
            .or_else(|| now.allowed_angle.map(ValueInput::Number));
        // Where the panel's preview draws it: on what it is joined to.
        let place = joined.as_ref().map(|(b, _)| MountAt {
            occurrence: path_text(&b.occurrence.0),
            geometry: Some(b.geometry.clone()),
            frame: None,
            point: None,
            toward: None,
        });
        let mut plan = self.plan_on(PlanOn {
            edit: true,
            choice: &input.choice,
            rotate: input.rotate.as_ref(),
            depth: input.depth.as_ref(),
            length: input.length.as_ref(),
            to: to.as_ref(),
            allowed_angle: allowed.as_ref(),
            modeled_threads: input.modeled_threads.unwrap_or(now.modeled_threads),
            pick,
            at: None,
            joined,
            now: now.to.as_ref(),
        })?;
        plan.place = place;
        Ok(plan)
    }

    /// The name of a bound length's own parameter, which the part's length
    /// then is.
    fn run_parameter(&self, run: FeatureUid) -> Result<ValueInput, ModelError> {
        match self.feature(run).map(|entry| &entry.def) {
            Some(FeatureDef::BoundLength(bound)) => {
                Ok(ValueInput::Name(self.parameters().name(bound.parameter)))
            }
            _ => Err(refuse("The pipe's length has nothing to run to.")),
        }
    }

    fn place_piping(
        &mut self,
        plan: &PipingPlan,
        picked: &Picked,
        at: Option<MountAt>,
        input: &PipingInput,
    ) -> Result<PipingPlaced, ModelError> {
        let choice = &plan.chosen.choice;
        let part = PipingPlan::part(picked, choice);
        // On a picked flange the gasket comes first, and the flange on it.
        let mut set = crate::piping_set::FlangeSet::default();
        let mut at = at;
        let mut offset = plan.offset.clone();
        let flange_there = match &plan.target {
            Some(EndPick::End(end))
                if input.flange_set && picked.size.shape == PipeShape::Flange =>
            {
                picked
                    .pipe_end()
                    .is_some_and(|own| own.joint() == PortJoint::Flange)
                    .then(|| end.clone())
            }
            _ => None,
        };
        if let Some(end) = &flange_there
            && let Some(on) = self.place_gasket(end, input.depth.as_ref(), &mut set)?
        {
            at = Some(at_end(&on.path, on.feature));
            offset = None;
        }
        let mount = at.map(|at| MountInput {
            frame: Some(picked.end_name().to_owned()),
            at,
            rotate: plan.angle.clone(),
            offset,
            gap: plan.gap.clone(),
            flip: false,
            size: None,
            frame_choice: None,
            size_kept: Vec::new(),
            aim: plan.aim(),
        });
        // The bound length before the pipe, whose length it is.
        let mut run = None;
        let mut length = input.length.clone();
        if let (Some(to), Some(mount)) = (&plan.run, &mount) {
            let parameters = PipingPlan::parameters(picked, Some(ValueInput::Number(to.length)));
            let options = MountOptions {
                parameters: &parameters,
                config: None,
            };
            let start = match self
                .mount_preview(
                    MountSource::Library(&part),
                    Some(options),
                    Some(mount),
                    false,
                    false,
                )?
                .plan
            {
                Some(Ok(found)) => found.target,
                Some(Err(why)) => return Err(refuse(why)),
                None => return Err(refuse("Select where the pipe starts first.")),
            };
            let def = FeatureDef::BoundLength(self.run_def(to, &start)?);
            let uid = self.add_feature(&def, None)?.uid;
            length = Some(self.run_parameter(uid)?);
            run = Some(uid);
        }
        let inserted = self.insert_library(
            &part,
            &InsertOptions {
                link: true,
                mount,
                parameters: Some(PipingPlan::parameters(picked, length)),
                modeled_threads: plan.modeled_threads == Some(true),
                ..InsertOptions::default()
            },
        )?;
        let path = vec![inserted.occurrence];
        let connected = inserted.joint.map(|_| picked.end_name().to_owned());

        // The matching flange, the gasket between and the bolts.
        if input.flange_set && picked.size.shape == PipeShape::Flange {
            let parameters = PipingPlan::parameters(picked, None);
            match &flange_there {
                Some(end) => self.bolt_flanges(end, &path, picked.end_name(), &mut set)?,
                None => self.match_flange(&path, &part, &parameters, &mut set)?,
            }
        }
        // The seams at both ends of what was placed.
        let mut welds = Vec::new();
        if input.weld_seam {
            let near = match &plan.target {
                Some(EndPick::End(end)) => Some((picked.end_name().to_owned(), end.clone())),
                _ => None,
            };
            let far = plan.run.as_ref().and_then(|run| {
                let own = picked.size.ends.iter().enumerate();
                let mut own = own
                    .filter(|(k, _)| *k != picked.end)
                    .map(|(_, end)| end.name());
                Some((own.next_back()?.to_owned(), run.end.clone()?))
            });
            for (own, other) in near.into_iter().chain(far) {
                welds.extend(self.weld_ends(&path, &own, &other, &mut set.left_out)?);
            }
        }
        let from = set.last.as_ref().unwrap_or(&path);
        let next = self.next_end(
            from,
            if set.last.is_some() {
                None
            } else {
                connected.as_deref()
            },
        );
        Ok(PipingPlaced {
            component: inserted.component,
            occurrence: inserted.occurrence,
            joint: inserted.joint,
            run,
            set: set.items,
            welds,
            left_out: set.left_out,
            instead: plan.chosen.replaced.clone(),
            notes: plan.chosen.notes.clone(),
            next,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::frame;

    #[test]
    fn zero_degrees_is_up_on_a_level_line_and_along_x_on_an_upright_one() {
        let origin = [1.0, 2.0, 3.0];
        let base = |x: [f64; 3], z: [f64; 3]| base_angle(&frame(origin, x, z)).to_degrees();
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-9, "{a} is not {b}");
        near(base([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]), 0.0);
        near(base([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]), -90.0);
        near(base([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]), 0.0);
        // (Along X its y axis is z times x, -Y; from x = Y up is a quarter on.)
        near(base([0.0, 1.0, 0.0], [1.0, 0.0, 0.0]), 90.0);
        near(base([0.0, -1.0, 0.0], [1.0, 0.0, 0.0]), -90.0);
        // A line along no axis has no such place: the target's own x.
        let slant = std::f64::consts::FRAC_1_SQRT_2;
        near(base([0.0, 1.0, 0.0], [slant, 0.0, slant]), 0.0);
    }

    #[test]
    fn angles_are_shown_within_half_a_turn() {
        for (angle, shown) in [
            (270.0, -90.0),
            (-200.0, 160.0),
            (180.0, 180.0),
            (720.0, 0.0),
        ] {
            let got = turned(f64::to_radians(angle)).to_degrees();
            assert!((got - shown).abs() < 1e-9, "{angle}: {got}");
        }
    }
}
