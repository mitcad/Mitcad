// SPDX-License-Identifier: MIT
//! The motion an interference check goes over (mitcad#7238): a joint's free
//! motion over a range, or a motion study over its steps, and where it puts
//! the bodies.
//!
//! A joint's range is a study of one key, so both are placed by the one way
//! a study's playback is ([`Document::preview_study`]): the design's state
//! with the joints driven to their values, recomputed. Motion links,
//! constraints and flexible occurrences therefore follow as they do there.
//! Contact sets do not stop it: the check looks for the collisions past the
//! first one too.
//!
//! The poses are made by a fork of the document ([`Document::fork`]), so a
//! check changes nothing of the document, not its cache either, and they
//! are kept by their position for the pairs that ask again.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::analyses::InterferenceAnalysis;
use super::motion::{driven, driven_flexible, joint_motions};
use super::{Document, ModelError, invalid};
use crate::assembly::reopened_placement;
use crate::features::{Coupling, FeatureDef, ValueInput};
use crate::fingerprint::Fingerprint;
use crate::ids::{BodyUid, FeatureUid, OccurrenceUid};
use crate::joints::{ActiveJoint, FlexKey, Motion, Unit, path_placement, unit_fixed, unit_of};
use crate::kernel::Kernel;
use crate::monitor::RecomputeMonitor;
use crate::motion::{MotionStudy, StudyKey};
use crate::motion_links::coupled;
use crate::motion_search::turn_between;
use crate::recompute::{FeatureStatus, Recomputed, placement_bits};
use crate::transform::Transform;

/// The bodies are placed at so many equal steps at least, however few the
/// check asks for: a short gap in a collision shows at the same places.
pub const LEAST_STEPS: u32 = 48;
/// The most steps a check may ask for.
pub const MOST_STEPS: u32 = 10_000;
/// Between two positions the bodies are placed at nothing turns further
/// than this (radians): a turn seen only at its ends could have gone round.
const MOST_TURN: f64 = 15.0 * std::f64::consts::PI / 180.0;
/// The most a step is halved for it.
const MOST_SPLITS: u32 = 12;

/// The motion of an interference check as it is kept: a joint's
/// (`{"joint": "F7", "motion": "rz", "from": 0, "to": 1.57}`) or a study's
/// (`{"study": "Study1"}`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CheckedMotion {
    Study(CheckedStudy),
    Joint(CheckedJoint),
}

/// A motion study over all its steps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckedStudy {
    pub study: String,
}

/// One free motion of a joint over a range.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckedJoint {
    pub joint: FeatureUid,
    pub motion: Motion,
    /// The flexible occurrence it moves in, for it alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<OccurrenceUid>,
    /// mm or radians; left out: the joint's limits, a whole turn without.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<f64>,
    /// Where the whole turn of a kept check begins (radians, mitcad#7400):
    /// where the joint was then ([`Document::kept_motion`]). Only a turn
    /// that `from`, `to` and the limits leave open begins there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<f64>,
}

/// What a motion's positions count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionUnit {
    Millimetres,
    Radians,
    Steps,
}

impl MotionUnit {
    /// `mm`, `rad` or `step`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Millimetres => "mm",
            Self::Radians => "rad",
            Self::Steps => "step",
        }
    }
}

/// A checked motion with its range: positions run from 0 to its length.
#[derive(Debug, Clone, PartialEq)]
pub struct MotionRange {
    /// The keys of the joints over the positions.
    study: MotionStudy,
    /// The joint's value (or the study's step) at the position 0.
    pub from: f64,
    pub to: f64,
    pub unit: MotionUnit,
}

impl MotionRange {
    pub fn length(&self) -> f64 {
        (self.to - self.from).abs()
    }

    /// The joint's value or the study's step at a position.
    pub fn value(&self, position: f64) -> f64 {
        self.from + (self.to - self.from).signum() * position
    }

    /// The position of a joint's value or a study's step.
    pub fn position(&self, value: f64) -> f64 {
        ((value - self.from) * (self.to - self.from).signum()).clamp(0.0, self.length())
    }
}

/// Where a motion puts the bodies at a position.
#[derive(Debug, Clone, PartialEq)]
pub struct MotionPose {
    /// By the paths the poser was made for.
    pub placed: Vec<Transform>,
    /// The joints' values that turn, by occurrence and joint.
    turns: BTreeMap<(Option<OccurrenceUid>, FeatureUid, Motion), f64>,
    /// Why the motion cannot be made there, in words.
    pub failed: Option<String>,
}

/// A joint's motion that a check moves: in the joint's own component, or in
/// a flexible occurrence alone.
type StudyMove = (Option<OccurrenceUid>, FeatureUid, Motion);

/// The design's state at one position and what its recompute made, or why the
/// motion cannot be made there, in words.
type Posed<S> = Result<(super::DocState, Recomputed<S>), String>;

/// Places bodies along a motion ([`Document::motion_poser`]).
pub struct MotionPoser<K: Kernel> {
    doc: Document<K>,
    range: MotionRange,
    /// The occurrence paths of the bodies.
    paths: Vec<Vec<OccurrenceUid>>,
    /// The joints that fail in the design as it is: no fault of the motion.
    failing: BTreeSet<FeatureUid>,
    poses: BTreeMap<u64, Arc<MotionPose>>,
}

fn is_joint(def: &FeatureDef) -> bool {
    matches!(
        def,
        FeatureDef::Joint(_)
            | FeatureDef::AsBuiltJoint(_)
            | FeatureDef::ConstraintSet(_)
            | FeatureDef::RigidGroup(_)
            | FeatureDef::MotionLink(_)
    )
}

impl<K: Kernel> Document<K> {
    /// The range a checked motion goes over, or why there is none.
    pub fn motion_range(&self, motion: &CheckedMotion) -> Result<MotionRange, ModelError> {
        match motion {
            CheckedMotion::Study(CheckedStudy { study }) => {
                let study = self.motion_study(study)?.clone();
                if study.keys.is_empty() {
                    return Err(invalid(format!("{} has no keys", study.name)));
                }
                Ok(MotionRange {
                    from: 0.0,
                    to: f64::from(study.steps),
                    study,
                    unit: MotionUnit::Steps,
                })
            }
            CheckedMotion::Joint(joint) => self.joint_range(joint),
        }
    }

    fn joint_range(&self, asked: &CheckedJoint) -> Result<MotionRange, ModelError> {
        let entry = self
            .state
            .entry(asked.joint)
            .ok_or_else(|| invalid("the joint of the motion is not in the design"))?;
        let name = entry.name.clone();
        let turn = asked.motion.is_rotation();
        let mut study = MotionStudy {
            name: name.clone(),
            steps: 1,
            keys: vec![StudyKey {
                joint: asked.joint,
                occurrence: asked.occurrence,
                motion: asked.motion,
                points: vec![(0.0, 0.0)],
            }],
        };
        self.check_study(&study)?;
        if !self.result.joints.joints.contains_key(&asked.joint) {
            return Err(invalid(format!(
                "{name} is not in effect at the timeline marker"
            )));
        }
        self.refuse_cam_follower(asked)?;
        let (least, most) = self
            .state
            .joint_limits(asked.joint)
            .get(&asked.motion)
            .copied()
            .unwrap_or_default();
        let round = std::f64::consts::TAU;
        let no_range = || {
            invalid(format!(
                "{name} slides without limits: give the range to check, from and to"
            ))
        };
        let from = match asked.from.or(least) {
            Some(from) => from,
            None if turn => match asked.to.or(most) {
                Some(to) => to - round,
                None => self.turn_start(asked),
            },
            None => return Err(no_range()),
        };
        let to = match asked.to.or(most) {
            Some(to) => to,
            None if turn => from + round,
            None => return Err(no_range()),
        };
        if !(from.is_finite() && to.is_finite()) || (to - from).abs() < 1e-9 {
            return Err(invalid(format!(
                "the range of {name} to check has no length: from and to are the same"
            )));
        }
        let beyond = |value: f64| {
            least.is_some_and(|least| value < least - 1e-9)
                || most.is_some_and(|most| value > most + 1e-9)
        };
        if beyond(from) || beyond(to) {
            return Err(invalid(format!(
                "the range of {name} to check goes past the joint's limits"
            )));
        }
        study.keys[0].points = vec![(0.0, from), ((to - from).abs(), to)];
        Ok(MotionRange {
            study,
            from,
            to,
            unit: if turn {
                MotionUnit::Radians
            } else {
                MotionUnit::Millimetres
            },
        })
    }

    /// Where a whole turn that nothing limits begins: where the check was
    /// kept with it, else where the joint is now.
    fn turn_start(&self, asked: &CheckedJoint) -> f64 {
        let start = asked.start.unwrap_or_else(|| match asked.occurrence {
            Some(occurrence) => self.flexible_joint_value(occurrence, asked.joint, asked.motion),
            None => self.joint_value(asked.joint, asked.motion),
        });
        // (No -0: a kept state tells it from 0.)
        start + 0.0
    }

    /// A motion as a check is kept with it (mitcad#7400): a whole turn that
    /// nothing limits has where it begins written down, so that it stays
    /// the same range when the joint is driven. Any other motion has no
    /// `start`.
    pub fn kept_motion(&self, motion: &CheckedMotion) -> CheckedMotion {
        let mut kept = motion.clone();
        if let CheckedMotion::Joint(joint) = &mut kept {
            let (least, most) = self
                .state
                .joint_limits(joint.joint)
                .get(&joint.motion)
                .copied()
                .unwrap_or_default();
            let open = joint.motion.is_rotation()
                && joint.from.or(least).is_none()
                && joint.to.or(most).is_none();
            joint.start = open.then(|| self.turn_start(joint));
        }
        kept
    }

    /// A cam's follower follows its cam, as Drive Joint says (mitcad#466).
    fn refuse_cam_follower(&self, asked: &CheckedJoint) -> Result<(), ModelError> {
        for entry in self.state.features.iter().filter(|f| !f.suppressed) {
            if let FeatureDef::MotionLink(link) = &entry.def
                && matches!(link.coupling, Coupling::Cam { .. })
                && link.b.joint == asked.joint
                && link.b.motion == asked.motion
            {
                let name = |uid: FeatureUid| {
                    self.state
                        .entry(uid)
                        .map_or_else(String::new, |e| e.name.clone())
                };
                return Err(invalid(format!(
                    "{} follows the cam of {}: check the motion of {} instead",
                    name(asked.joint),
                    entry.name,
                    name(link.a.joint)
                )));
            }
        }
        Ok(())
    }

    /// The free motions of a joint, in their order; none for a feature that
    /// is no joint.
    pub fn free_motions(&self, joint: FeatureUid) -> Vec<Motion> {
        self.state
            .entry(joint)
            .and_then(|entry| joint_motions(&entry.def))
            .unwrap_or_default()
    }

    /// Places the bodies at `paths` along a motion. `monitor` stops it, the
    /// document's own where none is given.
    pub fn motion_poser(
        &self,
        range: MotionRange,
        paths: Vec<Vec<OccurrenceUid>>,
        monitor: Option<&Arc<RecomputeMonitor>>,
    ) -> Result<MotionPoser<K>, ModelError> {
        let mut doc = self
            .fork()
            .ok_or_else(|| invalid("a check over a motion is not available here"))?;
        // Its recomputes stop with the job and leave the job's progress to
        // the check.
        if let Some(monitor) = monitor.or(self.monitor()) {
            doc.set_monitor(Some(Arc::new(RecomputeMonitor::within(
                vec![Arc::clone(monitor)],
                None,
            ))));
        }
        let failing = failed_joints(&doc, &self.result)
            .into_iter()
            .map(|(uid, _)| uid)
            .collect();
        Ok(MotionPoser {
            doc,
            range,
            paths,
            failing,
            poses: BTreeMap::new(),
        })
    }

    /// What a check over a motion was made of, as a text that is another one
    /// once its result may be another: the bodies it checks and where the
    /// design places them, the joints and the motion. Where the checked
    /// joint (and what is linked to it) stands now is no part of it: the
    /// check moves it. A check in one flexible occurrence moves it there
    /// alone: where it stands in its own component is part of the state.
    /// The same for the design saved and opened again, once it is evaluated
    /// (mitcad#7382). None without a motion, or when its joint, study or a
    /// body is gone, as in a design not evaluated yet.
    pub fn checked_state(&self, def: &InterferenceAnalysis) -> Option<String> {
        let motion = def.motion.as_ref()?;
        let range = self.motion_range(motion).ok()?;
        let moves = self.study_moves(&range.study);
        let mut print = Fingerprint::new("interference over a motion");
        print.u32(1);
        let mut moved: BTreeSet<(FeatureUid, Motion)> = BTreeSet::new();
        for key in &range.study.keys {
            // One moved in a flexible occurrence alone stays where it is in
            // its component, whose other occurrences stand by that
            // (mitcad#7395).
            let mut next = Vec::new();
            if key.occurrence.is_none() {
                next.push((key.joint, key.motion));
            }
            while let Some((joint, motion)) = next.pop() {
                if moved.insert((joint, motion)) {
                    next.extend(
                        coupled(&self.state, joint, motion)
                            .into_iter()
                            .map(|(_, other, m)| (other, m)),
                    );
                }
            }
        }
        // A whole turn from where the joint stands goes through the same
        // places wherever that is, when it moves no other joint.
        let whole_turn = moved.len() == 1
            && range.unit == MotionUnit::Radians
            && (range.length() - std::f64::consts::TAU).abs() < 1e-9
            && matches!(motion, CheckedMotion::Joint(j) if j.from.is_none() && j.to.is_none());
        print.bool(whole_turn);
        if !whole_turn {
            print.f64(range.from).f64(range.to);
        }
        for key in &range.study.keys {
            print.str(&key.joint.to_string()).str(key.motion.as_str());
            print.option(key.occurrence, |p, o| {
                p.str(&o.to_string());
            });
            if !whole_turn {
                for (step, value) in &key.points {
                    print.f64(*step).f64(*value);
                }
            }
        }
        for entry in self.state.features.iter().filter(|f| !f.suppressed) {
            if !is_joint(&entry.def) {
                continue;
            }
            let mut joint = entry.def.clone();
            let position = match &mut joint {
                FeatureDef::Joint(j) => Some(&mut j.position),
                FeatureDef::AsBuiltJoint(j) => Some(&mut j.position),
                _ => None,
            };
            if let Some(position) = position {
                position.retain(|motion, _| !moved.contains(&(entry.uid, *motion)));
            }
            // Where a drag left the free joint the check moves.
            if let FeatureDef::Joint(j) = &mut joint {
                j.start
                    .retain(|motion, _| !moves.contains(&(None, entry.uid, *motion)));
            }
            // The fingerprint has its parameters by their names: their
            // values too.
            let mut values = Vec::new();
            let _ = joint.map_params(&mut |_, id| {
                values.push(self.state.parameters.value(*id));
                Ok::<_, ()>(ValueInput::Number(0.0))
            });
            print.str(&entry.uid.to_string());
            print.u128(crate::recompute::def_fingerprint(
                &joint,
                &self.state.parameters,
            ));
            for value in values {
                print.option(value, |p, v| {
                    p.f64(v);
                });
            }
        }
        let checked: BTreeSet<BodyUid> = def.bodies.iter().map(|b| b.body).collect();
        for body in &checked {
            self.body_shape(*body)?;
        }
        for (uid, shape) in self.result.bodies.iter() {
            if checked.is_empty() || checked.contains(uid) {
                print.str(&uid.to_string()).u128(shape.version);
            }
        }
        for occurrence in &self.checked_occurrences(&moves) {
            print
                .str(&occurrence.uid.to_string())
                .str(&occurrence.component.to_string())
                .str(&occurrence.parent.to_string());
            for bits in placement_bits(&reopened_placement(&occurrence.transform)) {
                print.u64(bits);
            }
            // It decides which side of a joint moves (mitcad#7384).
            print.bool(occurrence.grounded);
            if let Some(flex) = &occurrence.flexible {
                // The parent's joints may move a part of it alone
                // (mitcad#7387).
                print.str("flexible").bool(flex.free_parts);
                for (joint, motions) in &flex.position {
                    for (motion, value) in motions {
                        let checked = range.study.keys.iter().any(|key| {
                            key.occurrence == Some(occurrence.uid)
                                && key.joint == *joint
                                && key.motion == *motion
                        });
                        if !checked {
                            print
                                .str(&joint.to_string())
                                .str(motion.as_str())
                                .f64(*value);
                        }
                    }
                }
                for (joint, motions) in &flex.start {
                    print.str("start").str(&joint.to_string());
                    for (motion, value) in motions {
                        print.str(motion.as_str()).f64(*value);
                    }
                }
                for kept in &flex.placements {
                    print.str("part");
                    for step in &kept.path {
                        print.str(&step.to_string());
                    }
                    for bits in placement_bits(&kept.transform) {
                        print.u64(bits);
                    }
                }
            }
        }
        Some(format!("{:032x}", print.finish()))
    }

    /// The motions a study moves: its keys' and those linked to them. A link
    /// between joints of one component holds in each flexible occurrence of
    /// it too.
    fn study_moves(&self, study: &MotionStudy) -> BTreeSet<StudyMove> {
        let mut moves = BTreeSet::new();
        let mut next: Vec<StudyMove> = study
            .keys
            .iter()
            .map(|key| (key.occurrence, key.joint, key.motion))
            .collect();
        while let Some(at) = next.pop() {
            if !moves.insert(at) {
                continue;
            }
            let (occurrence, joint, motion) = at;
            for entry in self.state.features.iter().filter(|f| !f.suppressed) {
                let FeatureDef::MotionLink(link) = &entry.def else {
                    continue;
                };
                let inside = link.a.occurrence.is_none() && link.b.occurrence.is_none();
                for (this, other) in [(&link.a, &link.b), (&link.b, &link.a)] {
                    if this.joint != joint || this.motion != motion {
                        continue;
                    }
                    if inside {
                        next.push((occurrence, other.joint, other.motion));
                    } else if this.occurrence == occurrence {
                        next.push((other.occurrence, other.joint, other.motion));
                    }
                }
            }
        }
        moves
    }

    /// The occurrences as a check that makes `moves` depends on them
    /// (mitcad#7387): without what it sets itself, the places of the parts
    /// it moves ([`Document::places_set`]) and where drags left the free
    /// joints it moves in flexible occurrences. The kept placements are the
    /// ones a design file keeps.
    fn checked_occurrences(&self, moves: &BTreeSet<StudyMove>) -> Vec<crate::assembly::Occurrence> {
        let assembly = &self.state.assembly;
        let set = self.places_set(moves);
        let mut occurrences = assembly.occurrences.clone();
        for occurrence in &mut occurrences {
            let uid = occurrence.uid;
            if set.contains(&(Vec::new(), uid)) {
                occurrence.transform = Transform::IDENTITY;
            }
            occurrence.flexible = assembly.saved_flex(uid);
            let Some(flex) = &mut occurrence.flexible else {
                continue;
            };
            for (joint, motions) in &mut flex.start {
                motions.retain(|motion, _| {
                    !moves.contains(&(None, *joint, *motion))
                        && !moves.contains(&(Some(uid), *joint, *motion))
                });
            }
            flex.start.retain(|_, motions| !motions.is_empty());
            flex.placements.retain(|kept| {
                let Some((part, through)) = kept.path.split_last() else {
                    return false;
                };
                let mut chain = vec![uid];
                chain.extend_from_slice(through);
                !set.contains(&(chain, *part))
            });
        }
        occurrences
    }

    /// The occurrences whose place `moves` gives, wherever they are kept
    /// (an empty chain: placed in the joint's component itself): those that
    /// joints with a value for every motion lead to from something that
    /// stays, one of `moves` among them. A part that another joint leaves
    /// free, or a constraint holds, is not one of them: where it is kept
    /// says where it is.
    fn places_set(&self, moves: &BTreeSet<StudyMove>) -> BTreeSet<FlexKey> {
        let assembly = &self.state.assembly;
        let joints = &self.result.joints;
        let moved = |joint: &ActiveJoint, motion: Motion| {
            moves.contains(&(None, joint.uid, motion))
                || moves.contains(&(joint.under.first().copied(), joint.uid, motion))
        };
        // None: it stays.
        let unit = |joint: &ActiveJoint, side: &[OccurrenceUid]| {
            unit_of(assembly, joints, joint.component, side)
                .filter(|unit| !unit_fixed(assembly, unit, &[]))
        };
        let settled: Vec<(Option<Unit>, Option<Unit>, bool)> = joints
            .active
            .iter()
            .filter(|joint| joint.row.is_none())
            .filter(|joint| {
                let mut motions = joint.motions.iter();
                motions.all(|spec| spec.target.is_some() || moved(joint, spec.motion))
            })
            .map(|joint| {
                let by_check = joint.motions.iter().any(|spec| moved(joint, spec.motion));
                (unit(joint, &joint.a), unit(joint, &joint.b), by_check)
            })
            .collect();
        // Whether one of `moves` is on the way to them.
        let mut reached: BTreeMap<Unit, bool> = BTreeMap::new();
        let mut before = None;
        while before != Some(reached.len()) {
            before = Some(reached.len());
            for (a, b, by_check) in &settled {
                for (from, to) in [(a, b), (b, a)] {
                    let on_the_way = match from {
                        None => Some(false),
                        Some(from) => reached.get(from).copied(),
                    };
                    if let (Some(on_the_way), Some(to)) = (on_the_way, to)
                        && !reached.contains_key(to)
                    {
                        reached.insert(to.clone(), on_the_way || *by_check);
                    }
                }
            }
        }
        // A rigid group that recorded no places of its members holds them
        // as their own placements have them.
        let grouped_as_placed: BTreeSet<OccurrenceUid> = self
            .state
            .features
            .iter()
            .filter(|f| !f.suppressed)
            .filter_map(|f| match &f.def {
                FeatureDef::RigidGroup(group) if group.relative.is_none() => Some(group),
                _ => None,
            })
            .flat_map(|group| group.occurrences.iter().filter_map(|path| path.0.last()))
            .copied()
            .collect();
        reached
            .into_iter()
            .filter(|(unit, by_check)| *by_check && unit.members.is_disjoint(&grouped_as_placed))
            .flat_map(|(unit, _)| {
                let Unit { under, members } = unit;
                members.into_iter().map(move |o| (under.clone(), o))
            })
            .collect()
    }
}

/// The joints, constraints and links that failed, with why.
fn failed_joints<K: Kernel>(
    doc: &Document<K>,
    result: &Recomputed<K::Shape>,
) -> Vec<(FeatureUid, String)> {
    result
        .results
        .iter()
        .filter_map(|r| match &r.status {
            FeatureStatus::Failed(why) => {
                let entry = doc.state.entry(r.uid)?;
                is_joint(&entry.def).then(|| (r.uid, format!("{} fails: {why}", entry.name)))
            }
            _ => None,
        })
        .collect()
}

impl<K: Kernel> MotionPoser<K> {
    pub fn range(&self) -> &MotionRange {
        &self.range
    }

    /// How many positions the bodies were placed at.
    pub fn made(&self) -> usize {
        self.poses.len()
    }

    /// The design at a position, evaluated; the inner error is why the
    /// joints cannot be driven there, the outer one a cancel.
    fn design_at(&mut self, position: f64) -> Result<Posed<K::Shape>, ModelError> {
        let study = &self.range.study;
        // (A study's own steps are its positions.)
        let state = driven(&self.doc.state, &study.values_at(position))
            .and_then(|state| driven_flexible(&state, &study.flexible_values_at(position)));
        let state = match state {
            Ok(state) => state,
            Err(ModelError::Cancelled) => return Err(ModelError::Cancelled),
            Err(e) => return Ok(Err(e.to_string())),
        };
        // Only the joints' values differ from the document's state: what comes
        // before them in the timeline is taken from its results (mitcad#7642).
        match self.doc.compute_after(&state) {
            Ok(result) => Ok(Ok((state, result))),
            Err(ModelError::Cancelled) => Err(ModelError::Cancelled),
            Err(e) => Ok(Err(e.to_string())),
        }
    }

    /// Where the bodies are at a position; a cancel of the document's job is
    /// an error.
    pub fn pose(&mut self, position: f64) -> Result<Arc<MotionPose>, ModelError> {
        let key = (position + 0.0).to_bits();
        if let Some(pose) = self.poses.get(&key) {
            return Ok(Arc::clone(pose));
        }
        let pose = match self.design_at(position)? {
            Err(why) => MotionPose {
                placed: Vec::new(),
                turns: BTreeMap::new(),
                failed: Some(why),
            },
            Ok((_, result)) => {
                let failed = failed_joints(&self.doc, &result)
                    .into_iter()
                    .find(|(uid, _)| !self.failing.contains(uid))
                    .map(|(_, why)| why);
                let joints = &result.joints;
                let placed = self
                    .paths
                    .iter()
                    .map(|path| path_placement(&result.placements, &joints.flexed, path))
                    .collect();
                let mut turns = BTreeMap::new();
                for (uid, joint) in &joints.joints {
                    for (motion, value) in joint.values.iter().flatten() {
                        turns.insert((None, *uid, *motion), *value);
                    }
                }
                for (occurrence, of) in &joints.flex_values {
                    for (uid, values) in of {
                        for (motion, value) in values {
                            turns.insert((Some(*occurrence), *uid, *motion), *value);
                        }
                    }
                }
                turns.retain(|(_, _, motion), _| motion.is_rotation());
                MotionPose {
                    placed,
                    turns,
                    failed,
                }
            }
        };
        let pose = Arc::new(pose);
        self.poses.insert(key, Arc::clone(&pose));
        Ok(pose)
    }

    /// The occurrences the motion places elsewhere in the design than the
    /// document does at a position, as a preview's placements.
    pub fn placements(
        &mut self,
        position: f64,
    ) -> Result<Vec<(Vec<OccurrenceUid>, Transform)>, ModelError> {
        let (state, result) = self.design_at(position)?.map_err(invalid)?;
        Ok(self
            .doc
            .moved_placements(&state, &result.placements, &result.joints.flexed))
    }

    /// The positions to begin a search with: `steps` equal steps (at least
    /// [`LEAST_STEPS`]), a study's keys, and as many between them as it takes
    /// for no joint to turn far from one to the next. `stop` is asked between
    /// them: the positions up to there then.
    pub fn grid(
        &mut self,
        steps: u32,
        stop: &mut dyn FnMut(usize) -> bool,
    ) -> Result<Vec<f64>, ModelError> {
        let length = self.range.length();
        let steps = steps.clamp(LEAST_STEPS, MOST_STEPS);
        let mut at: Vec<f64> = (0..=steps)
            .map(|k| {
                if k == steps {
                    length
                } else {
                    length * f64::from(k) / f64::from(steps)
                }
            })
            .collect();
        at.extend(
            self.range
                .study
                .keys
                .iter()
                .flat_map(|key| key.points.iter().map(|(step, _)| *step))
                .filter(|step| *step > 0.0 && *step < length),
        );
        at.sort_by(f64::total_cmp);
        at.dedup_by(|a, b| (*a - *b).abs() < length * 1e-12);
        let mut out = vec![0.0];
        for w in at.windows(2) {
            // The halves still to look at, the nearest last.
            let mut ahead = vec![(w[1], 0)];
            let mut from = w[0];
            while let Some((to, splits)) = ahead.pop() {
                if stop(out.len()) {
                    return Ok(out);
                }
                let (a, b) = (self.pose(from)?, self.pose(to)?);
                let middle = f64::midpoint(from, to);
                if splits < MOST_SPLITS
                    && turned(&a, &b) > MOST_TURN
                    && middle > from
                    && middle < to
                {
                    ahead.push((to, splits + 1));
                    ahead.push((middle, splits + 1));
                } else {
                    out.push(to);
                    from = to;
                }
            }
        }
        Ok(out)
    }
}

/// The farthest anything turns from one pose to another (radians): the
/// joints' values, which tell a whole turn from none, and the bodies.
fn turned(a: &MotionPose, b: &MotionPose) -> f64 {
    let joints = a
        .turns
        .iter()
        .filter_map(|(joint, value)| Some((b.turns.get(joint)? - value).abs()));
    let bodies = a
        .placed
        .iter()
        .zip(&b.placed)
        .map(|(a, b)| turn_between(a, b));
    joints.chain(bodies).fold(0.0, f64::max)
}
