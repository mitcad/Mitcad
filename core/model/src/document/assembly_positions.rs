// SPDX-License-Identifier: MIT
//! Positions of an assembly in the document (mitcad#3395; the data in
//! `crate::assembly_positions`, their evaluation in `recompute/positions.rs`):
//! Capture Position, its rename, delete and capture again, Show Position,
//! and a projection made in a Position or moved to another.
//!
//! **Capture.** A Position takes the value of every free motion of the
//! joints before the marker, as Drive Joint reads it, but those that follow
//! another: a motion a motion link couples to one taken already, and a
//! motion driven by an expression of other parameters (it follows them,
//! parameter-driven kinematics). Inside flexible occurrences it takes the
//! values their joints have there, for each occurrence alone (mitcad#3705,
//! [`Document::captured_flexible_values`]), kept as that occurrence's own
//! values when the Position is evaluated or shown, as Drive Joint in a
//! flexible occurrence keeps them. Beside them it takes parameters: the
//! configuration's options unless others are named, so that a Position of
//! the reporter's kind (a carriage at points of its travel, five axes
//! driven by a few parameters) keeps the inputs that place the assembly.
//!
//! **Evaluation.** [`position_definition`]: the design's definition with
//! the Position's parameters set and its joints driven to its values (as
//! Play Study drives them: within their limits, the motions linked to them
//! following), through the whole timeline, with the features that use
//! Positions left out.
//!
//! **Show Position** drives the design itself there, one undo step: the
//! features that use Positions stay where their own Positions put their
//! sources.

use std::collections::BTreeSet;
use std::sync::Arc;

use super::motion::{JointValues, driven, joint_motions};
use super::{DocState, Document, ModelError, invalid};
use crate::assembly_positions::{
    AssemblyPosition, MISSING_POSITION, PositionJoint, PositionParameter, positions_used,
};
use crate::features::FeatureDef;
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::joints::Motion;
use crate::kernel::Kernel;
use crate::links::{OccurrenceLink, OccurrenceLinkExt};
use crate::notice::FeatureError;
use crate::parameters::Parameters;
use crate::recompute::{PositionState, position_checked, uses_positions};
use crate::sketch::ProjectionSource;
use crate::sketch::edit::EditReport;
use crate::transform::Transform;

/// The message of a Position that sets a joint the design no longer has.
const MISSING_JOINT: &str = "a joint the saved position sets is no longer in the design: capture \
                             the position again";

/// The message of a Position whose joint does not take its value.
const JOINT_REFUSED: &str = "a joint the saved position sets does not take its saved value: \
                             capture the position again";

/// The message of a Position that sets joints inside a flexible occurrence
/// the design no longer has, or has made rigid again (mitcad#3705).
const MISSING_FLEXIBLE: &str = "a flexible component the saved position moves joints in is no \
                                longer in the design or no longer flexible: capture the position \
                                again";

/// The message of a Position that sets a parameter the design no longer
/// has (deleted; a renamed one is followed,
/// [`DocState::follow_renames_in_positions`]).
const MISSING_PARAMETER: &str = "a parameter the saved position sets is no longer in the design: \
                                 capture the position again";

/// The message of a Position whose parameter does not take its value.
const PARAMETER_REFUSED: &str = "a parameter the saved position sets does not take its saved \
                                 value: capture the position again";

/// `state` with the Position's parameters set and its joints driven to its
/// values (Show Position's change); why not, in words with the detail
/// ([`FeatureError::text`]), when a joint or parameter it sets is gone or
/// refuses its value.
fn with_position_values(state: &DocState, position: &AssemblyPosition) -> Result<DocState, String> {
    let mut next = state.clone();
    for p in &position.parameters {
        let Some(id) = next.parameters.find(&p.name) else {
            return Err(FeatureError::new(MISSING_PARAMETER)
                .with_detail(format!(
                    "position {}: there is no parameter {}",
                    position.name, p.name
                ))
                .text());
        };
        let set = match (p.value, &p.text) {
            (Some(value), _) => next.parameters.set_value(id, value).map(|_| ()),
            (None, Some(text)) => next
                .parameters
                .set_expression(id, &crate::expr::text_literal(text))
                .map(|_| ()),
            (None, None) => Ok(()),
        };
        set.map_err(|e| {
            FeatureError::new(PARAMETER_REFUSED)
                .with_detail(format!("position {}: {}: {e}", position.name, p.name))
                .text()
        })?;
    }
    let mut values = JointValues::new();
    for j in &position.joints {
        let has = next
            .entry(j.joint)
            .and_then(|e| joint_motions(&e.def))
            .is_some_and(|m| m.contains(&j.motion));
        if !has {
            return Err(FeatureError::new(MISSING_JOINT)
                .with_detail(format!(
                    "position {}: there is no joint {} with {}",
                    position.name, j.joint, j.motion
                ))
                .text());
        }
        if j.occurrence.is_none() {
            values.entry(j.joint).or_default().insert(j.motion, j.value);
        }
    }
    if !values.is_empty() {
        next = driven(&next, &values).map_err(|e| {
            FeatureError::new(JOINT_REFUSED)
                .with_detail(format!("position {}: {e}", position.name))
                .text()
        })?;
    }
    // The values of flexible occurrences (mitcad#3705), after the design's
    // own joints, whose links may have released some of them.
    with_flexible_values(&mut next, position)?;
    Ok(next)
}

/// `state` with the flexible occurrences' own values of their joints'
/// motions that the Position keeps (mitcad#3705), as Drive Joint in a
/// flexible occurrence keeps them (`Document::drive_flexible_joint`):
/// each value held within the joint's limits, a free start a drag kept
/// giving way to it. Why not, in words with the detail, when such an
/// occurrence is gone or no longer flexible.
fn with_flexible_values(state: &mut DocState, position: &AssemblyPosition) -> Result<(), String> {
    for j in &position.joints {
        let Some(occurrence) = j.occurrence else {
            continue;
        };
        let limits = state.joint_limits(j.joint);
        let mut value = j.value;
        if let Some((min, max)) = limits.get(&j.motion) {
            if let Some(min) = min {
                value = value.max(*min);
            }
            if let Some(max) = max {
                value = value.min(*max);
            }
        }
        let Some(flex) = state
            .assembly
            .occurrence_mut(occurrence)
            .and_then(|o| o.flexible.as_mut())
        else {
            return Err(FeatureError::new(MISSING_FLEXIBLE)
                .with_detail(format!(
                    "position {}: occurrence {occurrence} is not in the design or not flexible",
                    position.name
                ))
                .text());
        };
        flex.position
            .entry(j.joint)
            .or_default()
            .insert(j.motion, value);
        if let Some(start) = flex.start.get_mut(&j.joint) {
            start.remove(&j.motion);
        }
        flex.start.retain(|_, m| !m.is_empty());
    }
    Ok(())
}

/// The definition a Position is evaluated in (see the module comment): the
/// design with the Position's values, its whole timeline, the features
/// that use Positions left out (suppressed), so that none sees itself.
pub(crate) fn position_definition(
    state: &DocState,
    position: &AssemblyPosition,
) -> Result<DocState, String> {
    let mut next = with_position_values(state, position)?;
    next.marker = next.features.len();
    for entry in &mut next.features {
        if !entry.suppressed && uses_positions(&entry.def) {
            Arc::make_mut(entry).suppressed = true;
        }
    }
    Ok(next)
}

/// The sketches' definitions with their projections where they were shown
/// ([`Document::shown_users`]): what a sketch keeps of a linked projection
/// is where it stays when it can no longer follow (a Position deleted, or
/// captured again where its joints do not hold), so a Position's change
/// first has them keep where they are shown.
fn keep_shown(state: &mut DocState, shown: Vec<(FeatureUid, crate::features::SketchDef)>) {
    for (uid, def) in shown {
        if let Some(entry) = state.features.iter_mut().find(|f| f.uid == uid) {
            Arc::make_mut(entry).def = FeatureDef::Sketch(def);
        }
    }
}

impl DocState {
    /// Has the parameters the saved Positions set follow their renames
    /// since `before` (mitcad#6737).
    pub(super) fn follow_renames_in_positions(&mut self, before: &Parameters) {
        for position in &mut self.assembly_positions {
            position.follow_renames(before, &self.parameters);
        }
    }
}

/// A Position's state as a refusal of a command (its message and detail).
fn refused(text: String) -> ModelError {
    invalid(text)
}

impl<K: Kernel> Document<K> {
    /// The saved Positions in the order they were captured.
    pub fn assembly_positions(&self) -> &[AssemblyPosition] {
        &self.state.assembly_positions
    }

    /// The index of the Position a text names: its name, else its id.
    fn position_index(&self, text: &str) -> Result<usize, ModelError> {
        let positions = &self.state.assembly_positions;
        positions
            .iter()
            .position(|p| p.name == text)
            .or_else(|| {
                let id: u32 = text.trim().parse().ok()?;
                positions.iter().position(|p| p.id == id)
            })
            .ok_or_else(|| invalid(format!("there is no saved position {text}")))
    }

    /// The Position a text names (its name, else its id).
    pub fn assembly_position(&self, text: &str) -> Result<&AssemblyPosition, ModelError> {
        Ok(&self.state.assembly_positions[self.position_index(text)?])
    }

    /// The sketches whose projections see geometry in the Position `id`.
    pub fn position_users(&self, id: u32) -> Vec<FeatureUid> {
        self.state
            .features
            .iter()
            .filter(|f| positions_used(&f.def).contains(&id))
            .map(|f| f.uid)
            .collect()
    }

    /// The id a new Position takes: past every one listed and every one a
    /// reference names, so that a deleted Position's references stay
    /// missing instead of finding a new one.
    fn next_position_id(&self) -> u32 {
        let listed = self.state.assembly_positions.iter().map(|p| p.id);
        let named = self
            .state
            .features
            .iter()
            .flat_map(|f| positions_used(&f.def));
        listed.chain(named).max().unwrap_or(0) + 1
    }

    /// What a Position captures now (see the module comment): the joints'
    /// free motions before the marker at their values, those that follow
    /// another left out, and the parameters `parameters` names (the
    /// configuration's options when None).
    fn captured_values(
        &self,
        parameters: Option<&[String]>,
    ) -> Result<(Vec<PositionJoint>, Vec<PositionParameter>), ModelError> {
        let state = &self.state;
        let marker = state.marker.min(state.features.len());
        let mut joints = Vec::new();
        // The motions that follow one taken already, through motion links.
        let mut following: BTreeSet<(FeatureUid, Motion)> = BTreeSet::new();
        for entry in state.features[..marker].iter().filter(|f| !f.suppressed) {
            let Some(motions) = joint_motions(&entry.def) else {
                continue;
            };
            let position = match &entry.def {
                FeatureDef::Joint(j) => &j.position,
                FeatureDef::AsBuiltJoint(j) => &j.position,
                _ => continue,
            };
            for motion in motions {
                // Driven by an expression of other parameters: it follows
                // them (the Position takes those it is to set).
                let by_expression = position
                    .get(&motion)
                    .and_then(|id| state.parameters.get(*id))
                    .is_some_and(|p| !p.dependencies().is_empty());
                if by_expression || following.contains(&(entry.uid, motion)) {
                    continue;
                }
                joints.push(PositionJoint {
                    joint: entry.uid,
                    motion,
                    value: self.joint_value(entry.uid, motion),
                    occurrence: None,
                });
                let mut queue = vec![(entry.uid, motion)];
                while let Some((joint, m)) = queue.pop() {
                    for (_, other, other_motion) in crate::motion_links::coupled(state, joint, m) {
                        if following.insert((other, other_motion)) {
                            queue.push((other, other_motion));
                        }
                    }
                }
            }
        }
        joints.extend(self.captured_flexible_values());
        let names: Vec<String> = match parameters {
            Some(names) => names.to_vec(),
            None => state.configurations.options.clone(),
        };
        let mut taken = Vec::new();
        for name in names {
            if taken.iter().any(|p: &PositionParameter| p.name == name) {
                continue;
            }
            let parameter = state
                .parameters
                .find(&name)
                .and_then(|id| state.parameters.get(id))
                .ok_or_else(|| invalid(format!("there is no parameter {name}")))?;
            taken.push(match parameter.text() {
                Some(text) => PositionParameter {
                    name,
                    value: None,
                    text: Some(text.to_owned()),
                },
                None => PositionParameter {
                    name,
                    value: Some(parameter.value()),
                    text: None,
                },
            });
        }
        Ok((joints, taken))
    }

    /// What a Position captures inside flexible occurrences (mitcad#3705):
    /// per flexible occurrence, each free motion of the joints that move
    /// inside it at its value there, for that occurrence alone
    /// ([`Document::flexible_joint_values`]), but those that follow
    /// another: a motion a motion link couples to a joint outside the
    /// occurrence (the design's own joint, or one of another flexible
    /// occurrence taken already), a motion coupled inside the occurrence to
    /// one taken already, and a motion driven by an expression of other
    /// parameters that the occurrence keeps no value of its own for.
    fn captured_flexible_values(&self) -> Vec<PositionJoint> {
        let state = &self.state;
        let marker = state.marker.min(state.features.len());
        let links: Vec<&crate::features::MotionLinkDef> = state.features[..marker]
            .iter()
            .filter(|f| !f.suppressed)
            .filter_map(|f| match &f.def {
                FeatureDef::MotionLink(l) => Some(l),
                _ => None,
            })
            .collect();
        // Driven by an expression of other parameters in its component's
        // design.
        let by_expression = |joint: FeatureUid, motion: Motion| {
            let position = match state.entry(joint).map(|e| &e.def) {
                Some(FeatureDef::Joint(j)) => j.position.get(&motion).copied(),
                Some(FeatureDef::AsBuiltJoint(j)) => j.position.get(&motion).copied(),
                _ => None,
            };
            position
                .and_then(|id| state.parameters.get(id))
                .is_some_and(|p| !p.dependencies().is_empty())
        };
        let mut taken: BTreeSet<(OccurrenceUid, FeatureUid, Motion)> = BTreeSet::new();
        let mut out = Vec::new();
        for (occurrence, by_joint) in &self.result.joints.flex_values {
            let Some(flex) = state
                .assembly
                .occurrence(*occurrence)
                .and_then(|o| o.flexible.as_ref())
            else {
                continue;
            };
            let o = *occurrence;
            // The motions that follow a joint outside the occurrence.
            let mut following: BTreeSet<(FeatureUid, Motion)> = BTreeSet::new();
            for l in &links {
                for (this, other) in [(&l.a, &l.b), (&l.b, &l.a)] {
                    if this.occurrence != Some(o) {
                        continue;
                    }
                    let outside = match other.occurrence {
                        None => true,
                        Some(p) if p == o => false,
                        Some(p) => taken.contains(&(p, other.joint, other.motion)),
                    };
                    if outside {
                        following.insert((this.joint, this.motion));
                    }
                }
            }
            // The motions coupled to (joint, motion) inside the occurrence:
            // through its component's own links, and links between two of
            // its joints.
            let inside = |joint: FeatureUid, motion: Motion| -> Vec<(FeatureUid, Motion)> {
                let mut found: Vec<(FeatureUid, Motion)> =
                    crate::motion_links::coupled(state, joint, motion)
                        .into_iter()
                        .map(|(_, other, m)| (other, m))
                        .collect();
                for l in &links {
                    if l.a.occurrence != Some(o) || l.b.occurrence != Some(o) {
                        continue;
                    }
                    for (this, other) in [(&l.a, &l.b), (&l.b, &l.a)] {
                        if this.joint == joint && this.motion == motion {
                            found.push((other.joint, other.motion));
                        }
                    }
                }
                found
            };
            for (joint, motions) in by_joint {
                for (motion, value) in motions {
                    let own = flex
                        .position
                        .get(joint)
                        .is_some_and(|m| m.contains_key(motion));
                    if following.contains(&(*joint, *motion))
                        || (!own && by_expression(*joint, *motion))
                        || !value.is_finite()
                    {
                        continue;
                    }
                    out.push(PositionJoint {
                        joint: *joint,
                        motion: *motion,
                        value: *value,
                        occurrence: Some(o),
                    });
                    taken.insert((o, *joint, *motion));
                    let mut queue = vec![(*joint, *motion)];
                    while let Some((j, m)) = queue.pop() {
                        for next in inside(j, m) {
                            if following.insert(next) {
                                queue.push(next);
                            }
                        }
                    }
                }
            }
        }
        out
    }

    /// Capture Position: a new Position of the joints' values and the
    /// parameters (see [`Document::captured_values`]), named `name` or
    /// `Position1`, `Position2`, ... One undo step that recomputes
    /// nothing. Refused without joints or parameters to keep.
    pub fn capture_assembly_position(
        &mut self,
        name: Option<&str>,
        parameters: Option<&[String]>,
    ) -> Result<AssemblyPosition, ModelError> {
        let name = match name.map(str::trim).filter(|n| !n.is_empty()) {
            Some(name) => {
                if self.position_index(name).is_ok() {
                    return Err(invalid(format!("a saved position {name} exists")));
                }
                name.to_owned()
            }
            None => (1..)
                .map(|n| format!("Position{n}"))
                .find(|n| self.position_index(n).is_err())
                .expect("a free name"),
        };
        let (joints, parameters) = self.captured_values(parameters)?;
        if joints.is_empty() && parameters.is_empty() {
            return Err(invalid(
                "there is nothing to capture: the design has no joint that moves and no \
                 parameter was chosen",
            ));
        }
        let position = AssemblyPosition {
            id: self.next_position_id(),
            name,
            joints,
            parameters,
        };
        position.check().map_err(invalid)?;
        let label = format!("Capture {}", position.name);
        let kept = position.clone();
        self.apply_with(|state| {
            state.assembly_positions.push(kept);
            Ok((label, (), false))
        })?;
        Ok(position)
    }

    /// Captures a Position again where the design is now, keeping its id
    /// and name, so that the references follow: its parameters as they
    /// were chosen unless `parameters` names others. One undo step.
    pub fn recapture_assembly_position(
        &mut self,
        position: &str,
        parameters: Option<&[String]>,
    ) -> Result<AssemblyPosition, ModelError> {
        let i = self.position_index(position)?;
        let old = self.state.assembly_positions[i].clone();
        let names: Vec<String> = match parameters {
            Some(names) => names.to_vec(),
            None => old.parameters.iter().map(|p| p.name.clone()).collect(),
        };
        let (joints, parameters) = self.captured_values(Some(&names))?;
        let new = AssemblyPosition {
            joints,
            parameters,
            ..old.clone()
        };
        if new == old {
            return Ok(new);
        }
        new.check().map_err(invalid)?;
        let label = format!("Capture {} Again", new.name);
        let kept = new.clone();
        let shown = self.shown_users(new.id);
        self.apply(|state| {
            keep_shown(state, shown);
            state.assembly_positions[i] = kept;
            Ok((label, ()))
        })?;
        Ok(new)
    }

    /// The sketches that see geometry in the Position `id`, each with its
    /// projections where the last evaluation showed them, when that differs
    /// from what the sketch keeps ([`Document::followed_sketch`]).
    fn shown_users(&self, id: u32) -> Vec<(FeatureUid, crate::features::SketchDef)> {
        self.state
            .features
            .iter()
            .filter(|f| positions_used(&f.def).contains(&id))
            .filter_map(|f| match &f.def {
                FeatureDef::Sketch(def) => Some((f.uid, self.followed_sketch(f.uid, def)?)),
                _ => None,
            })
            .collect()
    }

    /// Renames a Position; the references keep it (they name its id). One
    /// undo step that recomputes nothing.
    pub fn rename_assembly_position(
        &mut self,
        position: &str,
        new_name: &str,
    ) -> Result<(), ModelError> {
        let i = self.position_index(position)?;
        let new_name = new_name.trim();
        if new_name.is_empty() {
            return Err(invalid("the position needs a name"));
        }
        let old = self.state.assembly_positions[i].name.clone();
        if new_name == old {
            return Ok(());
        }
        if self.position_index(new_name).is_ok() {
            return Err(invalid(format!("a saved position {new_name} exists")));
        }
        let label = format!("Rename {old}");
        let new_name = new_name.to_owned();
        self.apply_with(|state| {
            state.assembly_positions[i].name = new_name;
            Ok((label, (), false))
        })
    }

    /// Deletes a Position. The references to it keep their last geometry
    /// and say that it is gone. One undo step.
    pub fn delete_assembly_position(&mut self, position: &str) -> Result<(), ModelError> {
        let i = self.position_index(position)?;
        let label = format!("Delete {}", self.state.assembly_positions[i].name);
        // Its projections stay where they are shown (the sketches keep them
        // there), as they can no longer follow.
        let shown = self.shown_users(self.state.assembly_positions[i].id);
        self.apply(|state| {
            keep_shown(state, shown);
            state.assembly_positions.remove(i);
            Ok((label, ()))
        })
    }

    /// Show Position: the design's joints driven to the Position's values
    /// and its parameters set, as Play Study keeps a step. One undo step;
    /// the features that use Positions stay where theirs put their
    /// sources. Refused, in words, when a joint or a parameter it sets is
    /// gone or refuses its value.
    pub fn show_assembly_position(&mut self, position: &str) -> Result<(), ModelError> {
        let position = self.assembly_position(position)?.clone();
        for j in &position.joints {
            // A flexible occurrence's own value changes the component it
            // is placed in (mitcad#3705), the joint's own its component.
            let component = match j.occurrence {
                Some(o) => self.state.assembly.occurrence(o).map(|o| o.parent),
                None => self.state.entry(j.joint).map(|e| e.component),
            };
            if let Some(component) = component {
                self.state.editable(component)?;
            }
        }
        let next = with_position_values(&self.state, &position).map_err(refused)?;
        let label = format!("Show {}", position.name);
        self.apply(|state| {
            *state = next;
            Ok((label, ()))
        })
    }

    /// A Position evaluated now (`recompute/positions.rs`) with the
    /// document's cache: refused, in words, when it is gone or cannot be
    /// evaluated.
    fn evaluated_position(&mut self, id: u32) -> Result<Arc<PositionState<K::Shape>>, ModelError> {
        let position = self
            .state
            .assembly_positions
            .iter()
            .find(|p| p.id == id)
            .cloned()
            .ok_or_else(|| invalid(MISSING_POSITION))?;
        let definition = position_definition(&self.state, &position).map_err(refused)?;
        let result = self.compute(&definition)?;
        position_checked(&self.state, &position, result).map_err(refused)
    }

    /// Where a projection into `sketch` sees its source in the Position
    /// `id` (Project in a Position): the bodies of `from` as the Position
    /// makes them, and the transform from `from` into the sketch's
    /// component where it places both occurrences of `link`.
    pub(crate) fn position_source(
        &mut self,
        id: u32,
        link: &OccurrenceLink,
        sketch: FeatureUid,
        from: ComponentUid,
    ) -> Result<(std::collections::BTreeMap<BodyUid, K::Shape>, Transform), ModelError> {
        let state = self.evaluated_position(id)?;
        let component = self
            .state
            .entry(sketch)
            .map_or(ComponentUid::ROOT, |e| e.component);
        let assembly = &self.state.assembly;
        let mut placement = |o: OccurrenceUid| {
            state
                .placements
                .get(&o)
                .copied()
                .or_else(|| assembly.occurrence(o).map(|o| o.transform))
                .unwrap_or(Transform::IDENTITY)
        };
        let transform = link
            .transform(assembly, component, &mut placement)
            .map_err(invalid)?;
        let transform = link
            .target_path(assembly, component)
            .ok()
            .and_then(|target| {
                crate::links::flexed_transform(
                    &link.source.0,
                    &target,
                    &mut placement,
                    &mut |prefix, o| crate::joints::flexed_step(&state.flexed, prefix, o),
                )
            })
            .unwrap_or(transform);
        let bodies = state
            .components
            .get(&from)
            .map(|bodies| {
                bodies
                    .iter()
                    .map(|(uid, b)| (*uid, b.value.clone()))
                    .collect()
            })
            .unwrap_or_default();
        Ok((bodies, transform))
    }

    /// Project (or Intersect, with `section`) of an edge, a face or a
    /// vertex of another component's body, or of the whole body, seen in the saved Position
    /// `position` (its name or id): as [`Document::project_from`] with
    /// `linked`, the projection's link naming the Position, so that the
    /// geometry stays where the Position puts it when the design moves.
    #[allow(clippy::too_many_arguments)]
    pub fn project_in_position(
        &mut self,
        sketch: FeatureUid,
        source: Option<&crate::topo::TopoName>,
        body: Option<BodyUid>,
        occurrence: Option<&[OccurrenceUid]>,
        context: Option<&[OccurrenceUid]>,
        section: bool,
        construction: bool,
        position: &str,
    ) -> Result<EditReport, ModelError> {
        let id = self.assembly_position(position)?.id;
        if occurrence.is_none() {
            return Err(invalid(
                "only geometry of another component can be seen in a saved position: pick it \
                 where its occurrence shows it",
            ));
        }
        self.project_or_section_in(
            sketch,
            source,
            body,
            true,
            occurrence,
            context,
            section,
            false,
            construction,
            Some(id),
        )
    }

    /// The Position a projection of `sketch` sees its source in, changed
    /// (mitcad#3395, the projection's Position picked again): `position`
    /// by name or id, or None for the design as it is. Only a linked
    /// projection of another component's body. One undo step; the
    /// projected geometry follows its source there.
    pub fn set_projection_position(
        &mut self,
        sketch: FeatureUid,
        projection: usize,
        position: Option<&str>,
    ) -> Result<EditReport, ModelError> {
        let id = match position {
            Some(text) => Some(self.assembly_position(text)?.id),
            None => None,
        };
        let label = match position {
            Some(_) => "Project in a Position in {sketch}",
            None => "Project in the Design as It Is in {sketch}",
        };
        // Its projections where they are shown, kept by the sketch first:
        // one that then cannot follow stays there.
        let followed = match self.state.entry(sketch).map(|e| &e.def) {
            Some(FeatureDef::Sketch(def)) => self.followed_sketch(sketch, def),
            _ => None,
        };
        let ((), report) = self.edit_sketch(sketch, label, |edit| {
            if let Some(followed) = followed {
                edit.def = followed;
            }
            let p = edit
                .def
                .projections
                .get_mut(projection)
                .ok_or_else(|| "the sketch has no such projection".to_owned())?;
            if !matches!(p.source, ProjectionSource::Topo(_) | ProjectionSource::Body) {
                return Err(
                    "only a projection of a body's geometry can be seen in a saved \
                            position"
                        .to_owned(),
                );
            }
            let link = p.link.as_mut().ok_or_else(|| {
                "only a projection of another component's geometry can be seen in a saved \
                 position"
                    .to_owned()
            })?;
            link.position = id;
            Ok(())
        })?;
        Ok(report)
    }
}
