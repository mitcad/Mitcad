// SPDX-License-Identifier: MIT
//! Mass property overrides (mitcad#5822; `reference/construction-measure.md`,
//! "Mass property overrides"): a measured mass, and optionally a center of
//! mass and moments of inertia, that stand for what the geometry and the
//! materials give, for a body, a component's definition or one occurrence.
//!
//! **What is stored** ([`DocState::mass_overrides`]): by target, the mass
//! (kg, greater than zero), the center (mm, in the target's own
//! coordinates: the body's component's for a body, the component's for a
//! component or an occurrence) and the inertia tensor about that center
//! along the same axes (kg mm², symmetric, products as the tensor's entries,
//! `-∫xy dm`, as the `properties` query writes `inertia`). They are part of
//! the definition: saved with the design, undone and redone, and untouched
//! by edits of the geometry or the materials. Restore (`set_mass_override`
//! with None) takes the override away; the material assignments were never
//! changed, so the calculated values come back.
//!
//! **Which override counts** ([`Document::applied_mass_override`]): for a
//! body placed by an occurrence path, the outermost occurrence or component
//! override on that path within what is measured (an occurrence's own
//! before its component's definition), which then stands for its whole
//! subtree once; else the body's at that placement, else the body's. What
//! is measured is given by `from`, the depth of the measured component's
//! placement: a whole-design total counts every component override, the
//! component itself and those below it count when a component is measured,
//! and a body measured alone counts only its own. So a child keeps its own
//! values for separate inspection. At each target this design's own
//! override counts first, then the one that the design linked there gives
//! (`linked_masses.rs`), so Restore shows that one again.
//!
//! **What an override gives** ([`overridden_properties`]): the mass; the
//! center given, else the calculated one; the inertia given, else the
//! calculated central inertia scaled with the mass. The calculated values
//! are those of the bodies it covers at their materials' densities, or at
//! one density for all when one has no material (a uniform distribution of
//! the volume). Without volume there is no estimate: the center and the
//! inertia not given are unavailable ([`ResolvedMass`]), never invented.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{DocState, Document, ModelError, invalid};
use crate::analysis::PhysicalProperties;
use crate::features::OccurrencePath;
use crate::ids::{BodyUid, ComponentUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::transform::Transform;

/// What a mass override is set on.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MassTarget {
    /// A body, wherever it is placed.
    Body(BodyUid),
    /// A body at one placement: the occurrences from the root to its
    /// component (never empty).
    BodyAt(BodyUid, Vec<OccurrenceUid>),
    /// A component's definition: every occurrence of it, with all it holds.
    Component(ComponentUid),
    /// One occurrence (the path from the root): the component it places,
    /// with all it holds, there only.
    Occurrence(Vec<OccurrenceUid>),
}

impl MassTarget {
    /// A body at a path from the root; the root's own body, whose path is
    /// empty, is there once.
    pub(super) fn body_at(body: BodyUid, path: Vec<OccurrenceUid>) -> Self {
        if path.is_empty() {
            Self::Body(body)
        } else {
            Self::BodyAt(body, path)
        }
    }

    /// Whether it stands for a component with all it holds.
    pub fn is_component(&self) -> bool {
        matches!(self, Self::Component(_) | Self::Occurrence(_))
    }
}

/// A measured mass with the optional center and inertia.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MassOverride {
    /// kg.
    pub mass: f64,
    /// mm, in the target's own coordinates.
    pub center: Option<[f64; 3]>,
    /// kg mm², about the center along the target's own axes; symmetric.
    pub inertia: Option<[[f64; 3]; 3]>,
}

impl MassOverride {
    /// Refuses what no physical object has, in words.
    pub fn check(&self) -> Result<(), String> {
        check_mass(self.mass)?;
        if let Some(center) = &self.center {
            check_center(center)?;
        }
        if let Some(inertia) = &self.inertia {
            check_inertia(inertia)?;
        }
        Ok(())
    }

    /// The same measured values in the coordinates `place` takes the
    /// target's own to (a rigid placement).
    pub(super) fn placed(&self, place: &Transform) -> Self {
        Self {
            mass: self.mass,
            center: self.center.map(|center| place.apply_point(center)),
            inertia: self.inertia.map(|inertia| turned(&inertia, place)),
        }
    }

    /// The inertia tensor of six values (`ixx`, `iyy`, `izz`, `ixy`, `ixz`,
    /// `iyz`, the tensor's entries).
    pub fn tensor(values: [f64; 6]) -> [[f64; 3]; 3] {
        let [xx, yy, zz, xy, xz, yz] = values;
        [[xx, xy, xz], [xy, yy, yz], [xz, yz, zz]]
    }

    /// The six values of a tensor, as [`MassOverride::tensor`] takes them.
    pub fn six(tensor: &[[f64; 3]; 3]) -> [f64; 6] {
        [
            tensor[0][0],
            tensor[1][1],
            tensor[2][2],
            tensor[0][1],
            tensor[0][2],
            tensor[1][2],
        ]
    }
}

/// Refuses a mass (in any unit) that is not a number greater than zero.
pub fn check_mass(mass: f64) -> Result<(), String> {
    if !(mass.is_finite() && mass > 0.0) {
        return Err("the mass must be a number greater than zero".to_owned());
    }
    Ok(())
}

/// Refuses a center of mass with a coordinate that is not finite.
pub fn check_center(center: &[f64; 3]) -> Result<(), String> {
    if center.iter().any(|c| !c.is_finite()) {
        return Err("each coordinate of the center of mass must be a finite number".to_owned());
    }
    Ok(())
}

/// An inertia tensor is physically possible when it is symmetric, finite,
/// its principal moments are not negative and none exceeds the other two
/// together (the triangle inequality of a body's moments).
pub fn check_inertia(inertia: &[[f64; 3]; 3]) -> Result<(), String> {
    if inertia.iter().flatten().any(|v| !v.is_finite()) {
        return Err("each moment of inertia must be a finite number".to_owned());
    }
    let size = inertia
        .iter()
        .flatten()
        .fold(0.0_f64, |a, v| a.max(v.abs()));
    let tolerance = 1e-9 * size.max(f64::MIN_POSITIVE);
    let pairs = [(0, 1), (0, 2), (1, 2)];
    if pairs
        .iter()
        .any(|&(i, j)| (inertia[i][j] - inertia[j][i]).abs() > tolerance)
    {
        return Err("the moments of inertia must be symmetric".to_owned());
    }
    let (moments, _) = principal(inertia);
    if moments[0] < -tolerance || moments[0] + moments[1] < moments[2] - tolerance {
        return Err(
            "these moments of inertia are physically impossible: each principal moment must be \
             at least zero and at most the sum of the other two"
                .to_owned(),
        );
    }
    Ok(())
}

/// The principal moments, ascending, and their unit axes.
pub fn principal(inertia: &[[f64; 3]; 3]) -> ([f64; 3], [[f64; 3]; 3]) {
    let (values, vectors) = crate::point_cloud_tools::symmetric_eigen(*inertia);
    let axes = std::array::from_fn(|k| std::array::from_fn(|i| vectors[i][k]));
    (values, axes)
}

/// Properties placed by `t` (rigid): the center moved, the inertia tensor
/// and the principal axes turned (L I Lᵀ); the rest stays.
pub fn placed_properties(p: &PhysicalProperties, t: &Transform) -> PhysicalProperties {
    let mut moved = *p;
    moved.center_of_mass = t.apply_point(p.center_of_mass);
    moved.inertia = turned(&p.inertia, t);
    moved.principal_axes = p.principal_axes.map(|axis| t.apply_vector(axis));
    moved
}

/// A tensor along the axes `t` turns its own into.
fn turned(inertia: &[[f64; 3]; 3], t: &Transform) -> [[f64; 3]; 3] {
    let l = &t.linear;
    std::array::from_fn(|i| {
        std::array::from_fn(|j| {
            (0..3)
                .map(|a| {
                    (0..3)
                        .map(|b| l[i][a] * inertia[a][b] * l[j][b])
                        .sum::<f64>()
                })
                .sum()
        })
    })
}

/// The values an override gives where it stands, and which of them could
/// be had.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedMass {
    /// In the design's (or the frame's) coordinates: the mass, the center,
    /// the inertia about it and its principal moments and axes; the volume
    /// and the area the calculated ones (the geometry's).
    pub properties: PhysicalProperties,
    /// False: neither given nor to be estimated (no volume); the center is
    /// then the calculated one of the geometry, not a center of mass.
    pub center_known: bool,
    pub inertia_known: bool,
}

/// What `value` gives where `place` turns its own coordinates into those
/// measured in; `calculated`: the covered bodies' properties together in
/// those coordinates (at their densities, or at one density for all when
/// one has no material), none when they could not be measured.
pub fn overridden_properties(
    value: &MassOverride,
    calculated: Option<&PhysicalProperties>,
    place: &Transform,
) -> ResolvedMass {
    let estimate = calculated.filter(|c| c.mass > 0.0 && c.mass.is_finite());
    let mut properties = calculated.copied().unwrap_or(PhysicalProperties {
        volume: 0.0,
        area: 0.0,
        mass: 0.0,
        center_of_mass: [0.0; 3],
        inertia: [[0.0; 3]; 3],
        principal_moments: [0.0; 3],
        principal_axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
    });
    properties.mass = value.mass;
    let center_known = match value.center {
        Some(center) => {
            properties.center_of_mass = place.apply_point(center);
            true
        }
        None => estimate.is_some(),
    };
    let inertia_known = match (value.inertia, estimate) {
        (Some(inertia), _) => {
            properties.inertia = turned(&inertia, place);
            true
        }
        (None, Some(calculated)) => {
            let scale = value.mass / calculated.mass;
            properties.inertia = calculated.inertia.map(|row| row.map(|v| v * scale));
            true
        }
        (None, None) => {
            properties.inertia = [[0.0; 3]; 3];
            false
        }
    };
    let (moments, axes) = principal(&properties.inertia);
    properties.principal_moments = moments;
    properties.principal_axes = axes;
    ResolvedMass {
        properties,
        center_known,
        inertia_known,
    }
}

/// The override that counts for a placed body ([`Document::applied_mass_override`]).
#[derive(Debug, Clone, PartialEq)]
pub struct AppliedMass {
    pub target: MassTarget,
    pub value: MassOverride,
    /// For a component's or an occurrence's override: how many occurrences
    /// of the body's path place the overridden component (the path's
    /// first that many); none for a body's.
    pub depth: Option<usize>,
    /// The linked component whose design gives it (mitcad#8185); None: it is
    /// this design's own.
    pub inherited: Option<ComponentUid>,
    /// The bodies of the component that it stands for, of a component of a
    /// linked design that came in as bodies alone. Empty: all it holds.
    pub part: Vec<BodyUid>,
}

impl AppliedMass {
    /// What it counts once for, of a body placed by `path`: the placement of
    /// the overridden component, and its part of it; None for a body's.
    pub fn group(&self, path: &[OccurrenceUid]) -> Option<(Vec<OccurrenceUid>, Vec<BodyUid>)> {
        let depth = self.depth?;
        Some((path[..depth].to_vec(), self.part.clone()))
    }
}

impl DocState {
    /// Mass overrides whose targets are gone go with them: a deleted
    /// component, occurrence or body's feature.
    pub(crate) fn prune_mass_overrides(&mut self) {
        if self.mass_overrides.is_empty() {
            return;
        }
        let overrides = std::mem::take(&mut self.mass_overrides);
        self.mass_overrides = overrides
            .into_iter()
            .filter(|(target, _)| self.mass_target_exists(target))
            .collect();
    }

    /// The overrides of the body `old`, everywhere and at one placement,
    /// are those of `new`, which took its place in its component (Convert
    /// to Features, mitcad#6308), before any `new` came with.
    #[doc(hidden)]
    pub fn replace_mass_body(&mut self, old: BodyUid, new: BodyUid) {
        if self.mass_overrides.is_empty() {
            return;
        }
        let of_old = |target: &MassTarget| match target {
            MassTarget::Body(body) | MassTarget::BodyAt(body, _) => *body == old,
            _ => false,
        };
        let (moved, mut kept): (BTreeMap<_, _>, BTreeMap<_, _>) =
            std::mem::take(&mut self.mass_overrides)
                .into_iter()
                .partition(|(target, _)| of_old(target));
        // One the new body came with (its source's own) gives way.
        kept.extend(moved.into_iter().map(|(target, value)| {
            let target = match target {
                MassTarget::BodyAt(_, path) => MassTarget::BodyAt(new, path),
                _ => MassTarget::Body(new),
            };
            (target, value)
        }));
        self.mass_overrides = kept;
    }

    /// Whether a target names what the design has (a body by its feature).
    pub(crate) fn mass_target_exists(&self, target: &MassTarget) -> bool {
        let path_exists = |path: &[OccurrenceUid]| {
            !path.is_empty() && path.iter().all(|o| self.assembly.occurrence(*o).is_some())
        };
        match target {
            MassTarget::Body(body) => self.entry(body.feature).is_some(),
            MassTarget::BodyAt(body, path) => {
                self.entry(body.feature).is_some() && path_exists(path)
            }
            MassTarget::Component(component) => {
                !component.is_root() && self.assembly.exists(*component)
            }
            MassTarget::Occurrence(path) => path_exists(path),
        }
    }
}

impl<K: Kernel> Document<K> {
    /// The mass overrides, by target.
    pub fn mass_overrides(&self) -> &BTreeMap<MassTarget, MassOverride> {
        &self.state.mass_overrides
    }

    /// A target's own override.
    pub fn mass_override(&self, target: &MassTarget) -> Option<&MassOverride> {
        self.state.mass_overrides.get(target)
    }

    /// The override that counts for body `body` placed by `path` (the
    /// occurrences from the root to its component, empty for the root's)
    /// where what is measured holds the component placed by the path's first
    /// `from` occurrences with all below it (0: the whole design; past the
    /// path's length: the body alone): the outermost occurrence's or
    /// component's override from there down (the occurrence's own first),
    /// else the body's at this placement, else the body's.
    pub fn applied_mass_override(
        &self,
        body: BodyUid,
        path: &[OccurrenceUid],
        from: usize,
    ) -> Option<AppliedMass> {
        if !self.state.has_masses() {
            return None;
        }
        // At one target this design's own first, then its linked design's.
        let found = |target: MassTarget, depth: Option<usize>| {
            let (value, inherited) = match self.mass_override(&target) {
                Some(value) => (*value, None),
                None => {
                    let (from, value) = self.inherited_mass_override(&target)?;
                    (value, Some(from))
                }
            };
            Some(AppliedMass {
                target,
                value,
                depth,
                inherited,
                part: Vec::new(),
            })
        };
        let assembly = &self.state.assembly;
        for depth in from.max(1)..=path.len() {
            let applied = found(MassTarget::Occurrence(path[..depth].to_vec()), Some(depth))
                .or_else(|| {
                    let component = assembly.occurrence(path[depth - 1])?.component;
                    found(MassTarget::Component(component), Some(depth))
                });
            if applied.is_some() {
                return applied;
            }
        }
        // A component of a linked design that came in as bodies alone: inside
        // the component that holds them, so also when that is measured.
        if from <= path.len().saturating_add(1)
            && let Some(part) = self.state.inherited_part(body)
        {
            let holder = path
                .last()
                .and_then(|o| assembly.occurrence(*o))
                .map(|o| MassTarget::Component(o.component));
            if holder.is_none_or(|holder| holder == part.target) {
                return Some(AppliedMass {
                    target: part.target,
                    value: part.value,
                    depth: Some(path.len()),
                    inherited: Some(part.from),
                    part: part.bodies,
                });
            }
        }
        if !path.is_empty()
            && let Some(applied) = found(MassTarget::BodyAt(body, path.to_vec()), None)
        {
            return Some(applied);
        }
        found(MassTarget::Body(body), None)
    }

    /// As [`Document::applied_mass_override`] for a body as a drawing or a
    /// list of `component` counts it, `path` leading from `component` to the
    /// body's component: the overrides below `component` (its own is the
    /// caller's), an occurrence's along the component's first path from the
    /// root.
    pub fn applied_mass_override_under(
        &self,
        body: BodyUid,
        component: ComponentUid,
        path: &[OccurrenceUid],
    ) -> Option<AppliedMass> {
        if !self.state.has_masses() {
            return None;
        }
        let above = if component.is_root() {
            Vec::new()
        } else {
            crate::links::first_path(&self.state.assembly, component, None).unwrap_or_default()
        };
        let mut full = above.clone();
        full.extend_from_slice(path);
        let mut applied = self.applied_mass_override(body, &full, above.len() + 1)?;
        if let Some(depth) = applied.depth.as_mut() {
            *depth -= above.len();
        }
        Some(applied)
    }

    /// What the user calls a target: the body's name (with the occurrence
    /// path that places it), the component's name, or the occurrence path's
    /// names (`Arm:2`, `Frame:1/Arm:1`).
    pub fn mass_target_name(&self, target: &MassTarget) -> String {
        let assembly = &self.state.assembly;
        let body_name = |body: &BodyUid| self.body_name(*body);
        match target {
            MassTarget::Body(body) => body_name(body),
            MassTarget::BodyAt(body, path) => {
                format!("{} in {}", body_name(body), assembly.path_name(path))
            }
            MassTarget::Component(component) => assembly.name(*component),
            MassTarget::Occurrence(path) => assembly.path_name(path),
        }
    }

    /// What the user calls what an override stands for: its target, with the
    /// bodies when it is a part of a component.
    pub fn applied_mass_name(&self, applied: &AppliedMass) -> String {
        let name = self.mass_target_name(&applied.target);
        if applied.part.is_empty() {
            return name;
        }
        let bodies: Vec<String> = applied.part.iter().map(|b| self.body_name(*b)).collect();
        format!("{name} ({})", bodies.join(", "))
    }

    /// Sets a target's override, or with None restores the calculated
    /// values (mitcad#5822): one undo step that recomputes nothing,
    /// `Override Mass Properties of Body1` or `Restore Mass Properties of
    /// Arm:2`; none when nothing changes. Refused for a target the design
    /// does not have, the root component, and values no object has.
    /// Whether anything changed.
    pub fn set_mass_override(
        &mut self,
        target: MassTarget,
        value: Option<MassOverride>,
    ) -> Result<bool, ModelError> {
        if let MassTarget::Component(component) = &target
            && component.is_root()
        {
            return Err(invalid(
                "the root component's mass is that of its bodies and components; override a body \
                 or a placed component instead",
            ));
        }
        if let MassTarget::BodyAt(_, path) | MassTarget::Occurrence(path) = &target
            && path.is_empty()
        {
            return Err(invalid("the occurrence path is empty"));
        }
        if !self.state.mass_target_exists(&target) {
            return Err(invalid(match &target {
                MassTarget::Body(body) | MassTarget::BodyAt(body, _)
                    if self.state.entry(body.feature).is_none() =>
                {
                    format!("there is no body {body}")
                }
                MassTarget::Component(component) => format!("there is no component {component}"),
                _ => "there is no such occurrence".to_owned(),
            }));
        }
        if let MassTarget::BodyAt(body, path) = &target {
            let component = path
                .last()
                .and_then(|o| self.state.assembly.occurrence(*o))
                .map(|o| o.component);
            if component.is_some() && component != self.body_component(*body) {
                return Err(invalid(format!(
                    "occurrence {} does not place body {}",
                    self.state.assembly.path_name(path),
                    self.mass_target_name(&MassTarget::Body(*body))
                )));
            }
        }
        if let Some(value) = &value {
            value.check().map_err(invalid)?;
        }
        if self.state.mass_overrides.get(&target) == value.as_ref() {
            return Ok(false);
        }
        let label = format!(
            "{} Mass Properties of {}",
            if value.is_some() {
                "Override"
            } else {
                "Restore"
            },
            self.mass_target_name(&target)
        );
        self.apply_with(|state| {
            match value {
                Some(value) => {
                    state.mass_overrides.insert(target, value);
                }
                None => {
                    state.mass_overrides.remove(&target);
                }
            }
            Ok((label, true, false))
        })
    }
}

/// A mass override as the design file keeps it: its target (`body`,
/// `body` with `occurrence`, `component`, or `occurrence`, a path by uids
/// `O1/O4`), `mass` (kg), `center` (mm) and `inertia` (`[ixx, iyy, izz,
/// ixy, ixz, iyz]`, kg mm²) when given.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MassOverrideFile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    body: Option<BodyUid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    component: Option<ComponentUid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    occurrence: Option<OccurrencePath>,
    mass: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    center: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    inertia: Option<[f64; 6]>,
}

impl MassOverrideFile {
    pub(crate) fn of(target: &MassTarget, value: &MassOverride) -> Self {
        let (body, component, occurrence) = match target {
            MassTarget::Body(body) => (Some(*body), None, None),
            MassTarget::BodyAt(body, path) => {
                (Some(*body), None, Some(OccurrencePath(path.clone())))
            }
            MassTarget::Component(component) => (None, Some(*component), None),
            MassTarget::Occurrence(path) => (None, None, Some(OccurrencePath(path.clone()))),
        };
        Self {
            body,
            component,
            occurrence,
            mass: value.mass,
            center: value.center,
            inertia: value.inertia.as_ref().map(MassOverride::six),
        }
    }

    /// Its target and values, checked as the command checks them; the
    /// targets' existence is the reader's.
    pub(crate) fn read(self) -> Result<(MassTarget, MassOverride), String> {
        let target = match (self.body, self.component, self.occurrence) {
            (Some(body), None, None) => MassTarget::Body(body),
            (Some(body), None, Some(path)) if !path.0.is_empty() => {
                MassTarget::BodyAt(body, path.0)
            }
            (None, Some(component), None) if !component.is_root() => {
                MassTarget::Component(component)
            }
            (None, None, Some(path)) if !path.0.is_empty() => MassTarget::Occurrence(path.0),
            _ => {
                return Err(
                    "names no body, body at an occurrence, placed component or occurrence"
                        .to_owned(),
                );
            }
        };
        let value = MassOverride {
            mass: self.mass,
            center: self.center,
            inertia: self.inertia.map(MassOverride::tensor),
        };
        value.check()?;
        Ok((target, value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-9 * b.abs().max(1.0)
    }

    #[test]
    fn impossible_values_are_refused_in_words() {
        let mass = |mass| MassOverride {
            mass,
            center: None,
            inertia: None,
        };
        assert!(mass(0.25).check().is_ok());
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(
                mass(bad).check().unwrap_err(),
                "the mass must be a number greater than zero"
            );
        }
        let center = MassOverride {
            center: Some([0.0, f64::NAN, 0.0]),
            ..mass(1.0)
        };
        assert!(center.check().unwrap_err().contains("center of mass"));
        // A rod's moments (0, 1, 1) are possible; (1, 1, 3) breaks the
        // triangle inequality, (-1, 2, 2) has a negative moment.
        let inertia = |six| MassOverride {
            inertia: Some(MassOverride::tensor(six)),
            ..mass(1.0)
        };
        assert!(inertia([0.0, 1.0, 1.0, 0.0, 0.0, 0.0]).check().is_ok());
        assert!(inertia([2.0, 3.0, 4.0, 0.5, -0.2, 0.1]).check().is_ok());
        for bad in [
            [1.0, 1.0, 3.0, 0.0, 0.0, 0.0],
            [-1.0, 2.0, 2.0, 0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0, 2.0, 0.0, 0.0],
        ] {
            assert!(
                inertia(bad)
                    .check()
                    .unwrap_err()
                    .contains("physically impossible"),
                "{bad:?}"
            );
        }
        assert!(
            inertia([1.0, f64::INFINITY, 1.0, 0.0, 0.0, 0.0])
                .check()
                .unwrap_err()
                .contains("finite")
        );
    }

    /// A tensor given along a component's axes turns with the component's
    /// placement: a quarter turn about Z swaps the X and Y moments and
    /// negates Ixy; the center moves with the placement.
    #[test]
    fn given_values_turn_and_move_with_the_placement() {
        let value = MassOverride {
            mass: 2.0,
            center: Some([10.0, 0.0, 0.0]),
            inertia: Some(MassOverride::tensor([1.0, 2.0, 2.5, 0.5, 0.0, 0.0])),
        };
        let place = Transform {
            linear: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            translation: [100.0, 0.0, 0.0],
        };
        let resolved = overridden_properties(&value, None, &place);
        assert!(resolved.center_known && resolved.inertia_known);
        let p = resolved.properties;
        assert_eq!(p.mass, 2.0);
        assert!(
            p.center_of_mass
                .iter()
                .zip([100.0, 10.0, 0.0])
                .all(|(a, b)| near(*a, b))
        );
        let expected = [[2.0, -0.5, 0.0], [-0.5, 1.0, 0.0], [0.0, 0.0, 2.5]];
        assert!(
            p.inertia
                .iter()
                .flatten()
                .zip(expected.iter().flatten())
                .all(|(a, b)| near(*a, *b)),
            "{:?}",
            p.inertia
        );
        // The principal moments of [[1, .5], [.5, 2]]: 1.5 ± √0.5.
        let low = 1.5 - 0.5_f64.sqrt();
        assert!(
            near(p.principal_moments[0], low),
            "{:?}",
            p.principal_moments
        );
    }

    /// A mass alone keeps the calculated center and scales the calculated
    /// central inertia; without volume there is no estimate.
    #[test]
    fn a_mass_alone_scales_the_calculated_values() {
        let calculated = PhysicalProperties {
            volume: 8000.0,
            area: 2400.0,
            mass: 0.5,
            center_of_mass: [1.0, 2.0, 3.0],
            inertia: [[4.0, 0.0, 0.0], [0.0, 4.0, 0.0], [0.0, 0.0, 4.0]],
            principal_moments: [4.0; 3],
            principal_axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        };
        let value = MassOverride {
            mass: 1.5,
            center: None,
            inertia: None,
        };
        let resolved = overridden_properties(&value, Some(&calculated), &Transform::IDENTITY);
        assert!(resolved.center_known && resolved.inertia_known);
        assert_eq!(resolved.properties.center_of_mass, [1.0, 2.0, 3.0]);
        assert!(near(resolved.properties.inertia[1][1], 12.0));
        assert_eq!(resolved.properties.volume, 8000.0);
        let empty = PhysicalProperties {
            volume: 0.0,
            mass: 0.0,
            ..calculated
        };
        let unknown = overridden_properties(&value, Some(&empty), &Transform::IDENTITY);
        assert!(!unknown.center_known && !unknown.inertia_known);
        assert_eq!(unknown.properties.mass, 1.5);
    }

    #[test]
    fn the_file_form_reads_back_and_refuses_what_names_nothing() {
        let target = MassTarget::BodyAt(
            "F2.b0".parse().unwrap(),
            vec!["O1".parse().unwrap(), "O4".parse().unwrap()],
        );
        let value = MassOverride {
            mass: 0.25,
            center: Some([1.0, 2.0, 3.0]),
            inertia: Some(MassOverride::tensor([1.0, 2.0, 2.5, 0.1, 0.2, 0.3])),
        };
        let file = MassOverrideFile::of(&target, &value);
        let text = serde_json::to_value(&file).unwrap();
        assert_eq!(text["occurrence"], "O1/O4");
        assert_eq!(
            text["inertia"],
            serde_json::json!([1.0, 2.0, 2.5, 0.1, 0.2, 0.3])
        );
        let read: MassOverrideFile = serde_json::from_value(text).unwrap();
        assert_eq!(read.read().unwrap(), (target, value));
        let nothing: MassOverrideFile =
            serde_json::from_value(serde_json::json!({"mass": 1.0})).unwrap();
        assert!(nothing.read().is_err());
        let root: MassOverrideFile =
            serde_json::from_value(serde_json::json!({"component": "C0", "mass": 1.0})).unwrap();
        assert!(root.read().is_err());
    }
}
