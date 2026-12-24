// SPDX-License-Identifier: MIT
//! Library designs of several parts (mitcad#2909; `docs/libraries.md`,
//! *Parts*; `reference/linked-designs.md`, "Library designs of several parts").
//!
//! A library component's manifest entry may name **parts**: groups of its
//! design's bodies by their names (`[{"id": "shell", "name": "Shell",
//! "bodies": ["Shell"]}, {"id": "lid", "name": "Lid", "bodies":
//! ["Lid"]}]`). A linked insert of such a design makes one component per
//! part, or only the part asked for (`library.part`); each is made by a
//! derived part of the one source the design keeps, with the part's
//! bodies only (`DerivedPartDef::bodies`), the same row and the same
//! options. Each part's mount frames are its own: the frames its `mounts`
//! names, then those on its bodies; a frame on no part's body (a fixed
//! plane, a datum) goes with the first part.
//!
//! The components record their part and the insert they came with
//! (`LibraryRef::part`); changing the options or the row of one
//! (`set_component_parameters`, Edit Options) or its version
//! (`update_library_parts`) changes every part inserted with it, so that
//! one configured design stays underneath. The parts list and the 3MF
//! files list each part as a component of its own, named after the whole
//! and the part (`Carry case 3x2 Lid`).
//!
//! A joint of the design between two of its parts (a lid's hinge on the
//! shell, mitcad#2948) joins the parts inserted together: a joint of the
//! component they are inserted into, as the design names it, with its
//! kind and limits, its origins on frames the parts' derived parts give
//! at the joint's origins (`joint.F12.a`), so that it follows their
//! options, rows and versions; it drives within its limits as any joint
//! does ([`part_joints`], [`DocState::join_parts`]).

use std::collections::{BTreeMap, BTreeSet};

use super::{DocState, Document, ModelError, invalid};
use crate::features::derived_part::joint_frame_name;
use crate::features::{FeatureDef, GeomRef, JointDef, JointOrigin, OccurrencePath, ValueInput};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::library::{DesignPart, LibraryRef, LibrarySource, PartRef, part_name};
use crate::parameters::ParamId;
use crate::transform::Transform;

/// The parts of `source` an insert makes: all of them, or the one whose
/// id is `wanted`. Empty for a design without parts (inserted whole).
pub(super) fn chosen_parts(
    source: &LibrarySource,
    wanted: Option<&str>,
) -> Result<Vec<DesignPart>, ModelError> {
    let Some(id) = wanted.map(str::trim) else {
        return Ok(source.parts.clone());
    };
    if source.parts.is_empty() {
        return Err(invalid(format!(
            "{} is one design without parts: it is inserted whole",
            source.name
        )));
    }
    match source.parts.iter().find(|p| p.id == id) {
        Some(part) => Ok(vec![part.clone()]),
        None => Err(invalid(format!(
            "{} has no part {id} (its parts: {})",
            source.name,
            source
                .parts
                .iter()
                .map(|p| p.id.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ))),
    }
}

/// Which part each mount frame of the design `state` belongs to, by the
/// frame's name: the part whose `mounts` names it, else the part one of
/// whose bodies the frame's joint origin lies on, else the first part.
/// Frames of parts not among `parts` are left out.
pub(super) fn frame_parts(
    state: &DocState,
    parts: &[DesignPart],
    all: &[DesignPart],
) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for (uid, spec) in super::mounts::listed_mounts(state) {
        let named = all.iter().find(|p| p.mounts.contains(&spec.name));
        let body = state.entry(uid).and_then(|entry| match &entry.def {
            FeatureDef::JointOrigin(def) => body_of(&def.geometry),
            _ => None,
        });
        let on = body
            .and_then(|b| state.body_names.get(&b))
            .and_then(|name| all.iter().find(|p| p.bodies.contains(name)));
        let owner = named.or(on).or(all.first());
        if let Some(k) = owner.and_then(|o| parts.iter().position(|p| p.id == o.id)) {
            out.insert(spec.name, k);
        }
    }
    out
}

/// A joint of a library design of several parts between two of the parts
/// an insert makes (mitcad#2948): its name and definition (its values as
/// numbers, its origins still the design's), the parts (indexes into the
/// parts made) its origins `a` and `b` lie on, and the names of the frames
/// of its origins their derived parts give.
pub(super) struct PartJoint {
    pub name: String,
    pub def: JointDef<ValueInput>,
    pub parts: [usize; 2],
    pub frames: [String; 2],
}

/// The joints of the design `state` (in the insert's options) between two
/// of `parts` (of `all`): joints that hold, each of whose origins lies on
/// the bodies of one part (the visible bodies placed in the occurrence it
/// is on, or the root's body it is on), two different parts both made. The
/// design was read from `file`; a cancel of `document`'s job stops it.
pub(super) fn part_joints<K: Kernel>(
    document: &Document<K>,
    state: &DocState,
    file: &str,
    parts: &[DesignPart],
    all: &[DesignPart],
) -> Result<Vec<PartJoint>, ModelError> {
    if parts.len() < 2 {
        return Ok(Vec::new());
    }
    let result = document.recompute_linked(state, file)?;
    let names = super::display_names(state, &result);
    let assembly = state.assembly.at_placements(&result.placements);
    let placement = |o: OccurrenceUid| {
        result
            .placements
            .get(&o)
            .copied()
            .unwrap_or(Transform::IDENTITY)
    };
    let owned = |c: ComponentUid| {
        result
            .owners
            .iter()
            .filter(|(_, owner)| **owner == c)
            .map(|(b, _)| *b)
            .collect::<Vec<_>>()
    };
    let instances: Vec<_> = assembly
        .instances(&placement, &owned)
        .into_iter()
        .filter(|i| i.visible && state.body_attributes.get(&i.body).is_none_or(|b| b.visible))
        .collect();
    // The one part made that the bodies are of: the parts that name them
    // (bodies of no part left aside), one of them, inserted.
    let part_of = |bodies: &[BodyUid]| -> Option<usize> {
        let ids: BTreeSet<&str> = bodies
            .iter()
            .filter_map(|b| names.get(b))
            .filter_map(|name| all.iter().find(|p| p.bodies.contains(name)))
            .map(|p| p.id.as_str())
            .collect();
        let mut ids = ids.into_iter();
        let (Some(id), None) = (ids.next(), ids.next()) else {
            return None;
        };
        parts.iter().position(|p| p.id == id)
    };
    let holding: BTreeSet<FeatureUid> = result
        .results
        .iter()
        .filter(|r| r.status.is_ok())
        .map(|r| r.uid)
        .collect();
    let mut out = Vec::new();
    for entry in &state.features[..state.marker.min(state.features.len())] {
        if entry.suppressed || !holding.contains(&entry.uid) {
            continue;
        }
        let FeatureDef::Joint(joint) = &entry.def else {
            continue;
        };
        let Some(base) = assembly.paths_to(entry.component).into_iter().next() else {
            continue;
        };
        let side = |origin: &JointOrigin| -> Option<usize> {
            let mut full = base.clone();
            full.extend(origin.occurrence.0.iter().copied());
            let bodies: Vec<BodyUid> = if full.is_empty() {
                body_of(&origin.geometry).into_iter().collect()
            } else {
                instances
                    .iter()
                    .filter(|i| i.path.starts_with(&full))
                    .map(|i| i.body)
                    .collect()
            };
            part_of(&bodies)
        };
        let (Some(a), Some(b)) = (side(&joint.a), side(&joint.b)) else {
            continue;
        };
        if a == b {
            continue;
        }
        let numbers = entry.def.map_params(&mut |_, id: &ParamId| {
            state
                .parameters
                .value(*id)
                .map(ValueInput::Number)
                .ok_or(())
        });
        let Ok(FeatureDef::Joint(def)) = numbers else {
            continue;
        };
        out.push(PartJoint {
            name: entry.name.clone(),
            def,
            parts: [a, b],
            frames: [
                joint_frame_name(entry.uid, false),
                joint_frame_name(entry.uid, true),
            ],
        });
    }
    Ok(out)
}

impl DocState {
    /// The design's joints between two parts of a library design inserted
    /// together (mitcad#2948), each a joint of `parent` between the parts'
    /// occurrences `occurrences` (by the index of the part made), its
    /// origins on the frames their derived parts `features` give, so that
    /// they follow the options; named as the design names them.
    pub(super) fn join_parts(
        &mut self,
        parent: ComponentUid,
        joints: &[PartJoint],
        occurrences: &[OccurrenceUid],
        features: &[FeatureUid],
    ) -> Result<Vec<FeatureUid>, ModelError> {
        let mut taken: BTreeSet<String> = self.features.iter().map(|f| f.name.clone()).collect();
        let mut made = Vec::with_capacity(joints.len());
        for joint in joints {
            let origin = |k: usize, frame: &str| JointOrigin {
                occurrence: OccurrencePath(vec![occurrences[k]]),
                geometry: GeomRef::Mount {
                    feature: features[k],
                    name: frame.to_owned(),
                },
                direction: None,
                frame_override: None,
            };
            let mut def = joint.def.clone();
            def.a = origin(joint.parts[0], &joint.frames[0]);
            def.b = origin(joint.parts[1], &joint.frames[1]);
            let name = crate::exchange::unique_name(&joint.name, &mut taken);
            let added = self.add_feature_in(&FeatureDef::Joint(def), Some(&name), parent)?;
            made.push(added.uid);
        }
        Ok(made)
    }
}

/// The body a joint origin's geometry lies on, if any.
fn body_of(geometry: &GeomRef) -> Option<crate::ids::BodyUid> {
    match geometry {
        GeomRef::Face { body, .. }
        | GeomRef::Edge { body, .. }
        | GeomRef::Vertex { body, .. }
        | GeomRef::Body(body) => Some(*body),
        _ => None,
    }
}

/// A part's record: the whole design's with the part, its designation
/// named after the part (none stays none).
pub(super) fn with_part(mut reference: LibraryRef, part: Option<&PartRef>) -> LibraryRef {
    if let Some(part) = part {
        if !reference.designation.trim().is_empty() {
            reference.designation = part_name(&reference.designation, &part.name);
        }
        reference.part = Some(part.clone());
    }
    reference
}

impl DocState {
    /// The components inserted together with `component` from one library
    /// design of several parts (mitcad#2909), `component` first; it alone
    /// for any other component.
    pub(crate) fn inserted_together(&self, component: ComponentUid) -> Vec<ComponentUid> {
        let mut out = vec![component];
        let Some(own) = self
            .assembly
            .component(component)
            .and_then(|c| c.library.as_ref())
            .filter(|l| l.part.is_some())
        else {
            return out;
        };
        out.extend(
            self.assembly
                .components
                .iter()
                .filter(|c| c.uid != component && c.build.is_none())
                .filter(|c| c.library.as_ref().is_some_and(|l| l.inserted_with(own)))
                .filter(|c| self.options_part(c.uid).is_some())
                .map(|c| c.uid),
        );
        out
    }
}

/// `changes` with the parts inserted together with each changed one
/// (mitcad#2909), each component once, the listed ones first: a part
/// takes the version and the row its fellow parts take.
pub(super) fn with_fellow_parts(
    state: &DocState,
    changes: &[super::LibraryChange],
) -> Vec<super::LibraryChange> {
    let mut out: Vec<super::LibraryChange> = changes.to_vec();
    for change in changes {
        for fellow in state
            .inserted_together(change.component)
            .into_iter()
            .skip(1)
        {
            if !out.iter().any(|c| c.component == fellow) {
                out.push(super::LibraryChange {
                    component: fellow,
                    ..change.clone()
                });
            }
        }
    }
    out
}

/// The bodies of the part `part` (its id) in the version `source` of its
/// library design, for its derived part; refused when that version no
/// longer has the part.
pub(super) fn part_bodies(
    source: &LibrarySource,
    part: &PartRef,
    component: &str,
) -> Result<Vec<String>, ModelError> {
    source
        .parts
        .iter()
        .find(|p| p.id == part.id)
        .map(|p| p.bodies.clone())
        .ok_or_else(|| {
            invalid(format!(
                "{component}: that version of {} no longer has this part",
                source.name
            ))
        })
}
