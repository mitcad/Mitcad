// SPDX-License-Identifier: MIT
//! Wings and Wing Structures in the document (mitcad#7196,
//! `features/wing_structure.rs`): what the feature itself cannot do, since
//! it only makes shapes. Its result tells what each body is
//! ([`WingStructureRecord`]).
//!
//! - **Names and folders.** The ribs and spars have the names the
//!   definition gives them (`Ribs 3`), and are in the folders `<feature>
//!   Ribs` and `<feature> Spars` of the Bodies folder. Both follow every
//!   edit until a person gives a body another name or folder. In the same way
//!   the panels, halves and wingtips of a wing that is several bodies are in
//!   a folder with the wing's name.
//! - **Materials.** A body without a material of its own is made of the one
//!   the definition gives it, before its component's.
//! - **Components.** With the output Components each body gets a
//!   `component_from_bodies` feature after the structure, as Create
//!   Components from Bodies makes them; an edit that changes which bodies
//!   there are adds and removes them, in its one undo step.
//! - **The wing.** While a computed structure uses its wing as a reference,
//!   the wing's bodies are left out of masses, bills of materials and of
//!   what is written without naming bodies: the structure stands in their
//!   place. A design that links this one takes that with the bodies
//!   ([`is_reference`]).

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use mitcad_wing::Refusal;

use super::components::is_default_body_name;
use super::{BodyView, DocState, Document, InstanceView, ModelError, invalid};
use crate::copied_faces::copied_objects;
use crate::exchange::unique_name;
use crate::features::path::{CurvePath, SketchResult};
use crate::features::wing::{WingDef, body_numbers};
use crate::features::wing_structure::built::ChordLimitDef;
use crate::features::wing_structure::built_settings::outline_of;
use crate::features::wing_structure::fit::{self, Places, Structure};
use crate::features::wing_structure::parts::{SourceUse, SparPathDef, StructureOutput};
use crate::features::wing_structure::record::{
    PartKind, StructurePart, WingMark, WingStructureRecord,
};
use crate::features::wing_structure::settings::Settings;
use crate::features::wing_structure::source::{NO_WING, Site, Source, panel_numbers};
use crate::features::wing_structure::{WingStructureDef, ids, path_points};
use crate::features::{
    BaseBody, ComponentFromBodiesDef, FeatureDef, FeatureEntry, PathRef, PatternObjects, ValueInput,
};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::material::{Material, numbered_from};
use crate::notice::said;
use crate::parameters::ParamId;
use crate::profile::SketchFrame;
use crate::recompute::{Output, Recomputed};

/// Why the reference wing of a structure is left out where no body is
/// named, in words.
pub const REFERENCE_WING: &str = "the wing that a wing structure is made in: the structure stands \
                                  in its place";

/// The computed structures of a result.
fn records<S>(
    result: &Recomputed<S>,
) -> impl Iterator<Item = (FeatureUid, &Arc<WingStructureRecord>)> {
    result
        .results
        .iter()
        .filter(|r| r.status.is_ok())
        .filter_map(|r| Some((r.uid, r.output.as_ref()?.extras.wing_structure.as_ref()?)))
}

/// Whether the body `body` of `state`, evaluated as `result`, only shows
/// where a wing's structure is ([`Document::is_reference_body`]): the body
/// of a Wing that a computed Wing Structure uses as its reference, one that
/// is such a body in the linked design it comes from, or a copy of such a
/// body that a feature made together with one of its structure.
pub(crate) fn is_reference<S>(state: &DocState, result: &Recomputed<S>, body: BodyUid) -> bool {
    let uid = body.feature;
    match state.entry(uid).map(|entry| &entry.def) {
        Some(FeatureDef::Wing(_)) => records(result)
            .any(|(_, record)| record.source == uid && record.source_use == SourceUse::Reference),
        // The link's base feature records it (`document/linked_looks.rs`).
        Some(FeatureDef::Base(base)) => base
            .body_numbered(body.index)
            .is_some_and(|body| body.reference),
        // Linked with options, or a copy that a feature made.
        Some(_) => own_mark(state, result, body, false).is_some_and(|mark| mark.reference),
        None => false,
    }
}

/// The output of the feature `uid`: where its place on the timeline says,
/// not looked for, as this is asked for every body.
fn output_of<'a, S>(
    state: &DocState,
    result: &'a Recomputed<S>,
    uid: FeatureUid,
) -> Option<&'a Output<S>> {
    let at = state.position(uid)?;
    let made = match result.results.get(at) {
        Some(made) if made.uid == uid => made,
        _ => result.result(uid)?,
    };
    if !made.status.is_ok() {
        return None;
    }
    made.output.as_deref()
}

/// What `body` is to a structure that stands in the place of its wing, with
/// the text of its wing in its own component. `linked`: it comes through a
/// link.
fn own_mark<S>(
    state: &DocState,
    result: &Recomputed<S>,
    body: BodyUid,
    linked: bool,
) -> Option<WingMark> {
    let uid = body.feature;
    let (wing, reference) = match &state.entry(uid)?.def {
        FeatureDef::Wing(_) => {
            is_reference(state, result, body).then(|| (uid.0.to_string(), true))?
        }
        FeatureDef::WingStructure(_) => {
            let output = output_of(state, result, uid)?;
            let record = output.extras.wing_structure.as_ref()?;
            (record.source_use == SourceUse::Reference && record.part(body).is_some())
                .then(|| (record.source.0.to_string(), false))?
        }
        FeatureDef::Base(base) => {
            let body = base.body_numbered(body.index)?;
            let wing = body.wing.as_ref()?;
            // The bodies of a link are in a feature for each component;
            // those of a paste or another copy are in this one alone.
            let wing = if linked {
                wing.clone()
            } else {
                format!("{}.{wing}", uid.0)
            };
            (wing, body.reference)
        }
        FeatureDef::DerivedPart(_) => {
            let output = output_of(state, result, uid)?;
            return output.extras.wing_bodies.get(&body.index).cloned();
        }
        def => return copied_mark(state, result, def, body, linked),
    };
    Some(WingMark { wing, reference })
}

/// [`own_mark`] of a copy that the feature `def` made (Move/Copy with Copy, a
/// Mirror or a pattern of bodies or of such patterns, a Derive), known by the
/// body it was made from. Its text is another one for each instance. A wing
/// copied without a body of its structure is a body as any other: every
/// instance has a copy of each body that the feature copies, so one among
/// those is in the same instance.
fn copied_mark<S>(
    state: &DocState,
    result: &Recomputed<S>,
    def: &FeatureDef,
    body: BodyUid,
    linked: bool,
) -> Option<WingMark> {
    let uid = body.feature;
    let mark_of = |body: BodyUid| {
        // Each is from an earlier feature, so this comes to an end.
        if body.feature == uid {
            return None;
        }
        own_mark(state, result, body, linked)
    };
    let beside = |mark: &WingMark, bodies: &mut dyn Iterator<Item = BodyUid>| {
        if !mark.reference {
            return true;
        }
        let mut last = None;
        for other in bodies {
            // The copies of one body follow each other: asked once.
            if last.replace(other) == Some(other) {
                continue;
            }
            if mark_of(other).is_some_and(|other| !other.reference && other.wing == mark.wing) {
                return true;
            }
        }
        false
    };
    let once = match def {
        FeatureDef::Derive(def) => Some(&def.bodies),
        FeatureDef::Move(def) if def.copy => Some(&def.bodies),
        _ => None,
    };
    let (mark, instance, kept) = if let Some(bodies) = once {
        let mark = mark_of(*bodies.get(body.index as usize)?)?;
        let kept = beside(&mark, &mut bodies.iter().copied());
        (mark, 0, kept)
    } else {
        let objects = copied_objects(def)?;
        let made = &output_of(state, result, uid)?.made_from;
        let source = *made.get(&body)?;
        let mark = mark_of(source)?;
        match objects {
            // Numbered element by element.
            PatternObjects::Bodies { bodies } => {
                let instance = body.index as usize / bodies.len().max(1);
                let kept = beside(&mark, &mut bodies.iter().copied());
                (mark, instance, kept)
            }
            // Numbered body by body, each at the same elements.
            PatternObjects::Features { .. } => {
                let copies = made.range(..body).filter(|(_, from)| **from == source);
                let instance = copies.count();
                let kept = beside(&mark, &mut made.values().copied());
                (mark, instance, kept)
            }
            _ => return None,
        }
    };
    kept.then(|| WingMark {
        wing: format!("{}.{instance}.{}", uid.0, mark.wing),
        reference: mark.reference,
    })
}

/// What the body `body`, placed through the occurrences `path`, is to a
/// structure that stands in the place of its wing: that wing
/// ([`is_reference`]) or a body of the structure, both with one text. Each
/// placement of the component that they are in has its own, and so has each
/// placement of a link that they come through. None for any other body.
pub(crate) fn wing_mark<S>(
    state: &DocState,
    result: &Recomputed<S>,
    body: BodyUid,
    path: &[OccurrenceUid],
) -> Option<WingMark> {
    let uid = body.feature;
    let entry = state.entry(uid)?;
    let assembly = &state.assembly;
    let on_the_way = |holds: &dyn Fn(ComponentUid) -> bool| {
        path.iter().position(|o| {
            assembly
                .occurrence(*o)
                .is_some_and(|placed| holds(placed.component))
        })
    };
    let link = on_the_way(&|c| assembly.component(c).is_some_and(|c| c.link.is_some()));
    let WingMark { wing, reference } = own_mark(state, result, body, link.is_some())?;
    // The placement of the component that holds both: the outermost link
    // on the way, else the feature's own.
    let depth = link
        .or_else(|| on_the_way(&|c| c == entry.component))
        .map_or(0, |at| at + 1);
    let mut text = String::new();
    for occurrence in &path[..depth] {
        text.push_str(&occurrence.0.to_string());
        text.push('.');
    }
    text.push_str(&wing);
    Some(WingMark {
        wing: text,
        reference,
    })
}

/// The bodies read from a design are to a wing's structure what they are
/// there (`marks`, one per body).
pub(super) fn mark_wings(
    bodies: &mut [BaseBody],
    marks: impl IntoIterator<Item = Option<WingMark>>,
) {
    for (body, mark) in bodies.iter_mut().zip(marks) {
        body.reference = mark.as_ref().is_some_and(|mark| mark.reference);
        body.wing = mark.map(|mark| mark.wing);
    }
}

/// Of bodies that are a copy by themselves: a wing without a body of its
/// structure among them is a body as any other.
pub(super) fn leave_lone_wings(bodies: &mut [BaseBody]) {
    let structures: BTreeSet<String> = bodies
        .iter()
        .filter(|body| !body.reference)
        .filter_map(|body| body.wing.clone())
        .collect();
    for body in bodies {
        if body
            .wing
            .as_ref()
            .is_some_and(|wing| !structures.contains(wing))
        {
            body.reference = false;
            body.wing = None;
        }
    }
}

/// The structure `uid` of a result.
fn record_of<S>(result: &Recomputed<S>, uid: FeatureUid) -> Option<&Arc<WingStructureRecord>> {
    records(result).find(|(of, _)| *of == uid).map(|(_, r)| r)
}

/// The folder a part of the structure `name` goes into.
fn folder_of(name: &str, record: &WingStructureRecord, part: &StructurePart) -> Option<String> {
    if record.output != StructureOutput::Bodies {
        return None;
    }
    match part.kind {
        PartKind::Rib => Some(format!("{name} Ribs")),
        PartKind::Spar => Some(format!("{name} Spars")),
        PartKind::Edge => Some(format!("{name} Edge Stock")),
        PartKind::Skin => Some(format!("{name} Skins")),
        PartKind::Joint => Some(format!("{name} Joints")),
        PartKind::Control | PartKind::Hinge => Some(format!("{name} Control Surfaces")),
        PartKind::Joined => None,
    }
}

/// Whether `name` is one that a structure gives the body `body` by
/// itself, whatever its number was: for a body whose structure had no
/// result before.
fn given_by(def: &WingStructureDef, body: BodyUid, name: &str) -> bool {
    use mitcad_wing::keys::{BodyOf, PartClass};
    let after = |start: &str| -> Option<String> {
        Some(name.strip_prefix(start)?.replacen(" (mirrored)", "", 1))
    };
    match BodyOf::from_number(body.index) {
        Some(BodyOf::Rib(key)) => def
            .ribs
            .iter()
            .filter(|group| ids::group_number(&group.id) == Ok(key.group))
            .filter_map(|group| after(ids::group_name(group)))
            .any(|rest| {
                let rest = rest.trim_start();
                let number = rest.split(' ').next().unwrap_or_default();
                !number.is_empty()
                    && number.bytes().all(|b| b.is_ascii_digit())
                    && numbered_from(rest, number)
            }),
        Some(BodyOf::Spar { spar, .. }) => def
            .spars
            .iter()
            .filter(|one| ids::spar_number(&one.id) == Ok(spar))
            .filter_map(|one| after(ids::spar_name(one)))
            .any(|rest| numbered_from(&rest, "")),
        Some(BodyOf::Part { class, number, .. }) => {
            let own = |id: &str| ids::part_number(id, class.letter()) == Ok(number);
            let name = match class {
                PartClass::Edge => def.edges.iter().find(|e| own(&e.id)).map(ids::edge_name),
                PartClass::Skin => def.skins.iter().find(|k| own(&k.id)).map(ids::skin_name),
                PartClass::Joint => def.joints.iter().find(|j| own(&j.id)).map(ids::joint_name),
                PartClass::Control => {
                    let control = def.controls.iter().find(|c| own(&c.id));
                    control.map(ids::control_name)
                }
            };
            name.and_then(after)
                .is_some_and(|rest| numbered_from(&rest, ""))
        }
        _ => false,
    }
}

/// The materials a definition names.
fn named_materials(def: &WingStructureDef) -> BTreeSet<&str> {
    let groups = def.ribs.iter().map(|group| &group.material);
    let overrides = def.overrides.iter().map(|one| &one.material);
    let spars = def.spars.iter().map(|spar| &spar.material);
    let edges = def.edges.iter().map(|edge| &edge.material);
    let skins = def.skins.iter().map(|skin| &skin.material);
    let joints = def
        .joints
        .iter()
        .flat_map(|joint| [&joint.material, &joint.sleeve_material, &joint.pin_material]);
    let controls = def
        .controls
        .iter()
        .flat_map(|control| [&control.material, &control.hinge_material]);
    groups
        .chain(overrides)
        .chain(spars)
        .chain(edges)
        .chain(skins)
        .chain(joints)
        .chain(controls)
        .filter_map(|id| id.as_deref())
        .collect()
}

impl DocState {
    fn wing_structure(&self, uid: FeatureUid) -> Option<&WingStructureDef> {
        match &self.entry(uid)?.def {
            FeatureDef::WingStructure(def) => Some(def),
            _ => None,
        }
    }

    /// The definitions of the design's Wing Structures.
    fn wing_structures(&self) -> impl Iterator<Item = &WingStructureDef> {
        self.features.iter().filter_map(|entry| match &entry.def {
            FeatureDef::WingStructure(def) => Some(def),
            _ => None,
        })
    }

    /// Whether a Wing Structure names a material of the design for a rib or
    /// a spar: a link of the design gives its bodies that one
    /// ([`with_materials`], mitcad#7693).
    pub(super) fn structures_name_materials(&self) -> bool {
        self.wing_structures()
            .flat_map(named_materials)
            .any(|id| self.material(id).is_some())
    }

    /// Whether other values of the design's parameters can give a body of a
    /// Wing Structure another material while the bodies are the same ones
    /// (mitcad#7693): a joined solid has a material only while all its parts
    /// have the same one. A rib or a spar apart keeps its number and its
    /// group's or its override's material.
    pub(super) fn structure_materials_vary(&self) -> bool {
        self.wing_structures()
            .any(|def| def.output == StructureOutput::Joined && !named_materials(def).is_empty())
    }

    /// Refuses a material that is not there, as a Wing Structure is added
    /// or edited (`old`: its definition before). One that went since, with
    /// the library item it was, is no reason to refuse another change.
    pub(crate) fn check_structure_materials(
        &self,
        uid: FeatureUid,
        old: Option<&FeatureDef>,
    ) -> Result<(), ModelError> {
        let Some(def) = self.wing_structure(uid) else {
            return Ok(());
        };
        let known = match old {
            Some(FeatureDef::WingStructure(old)) => named_materials(old),
            _ => BTreeSet::new(),
        };
        match named_materials(def)
            .into_iter()
            .find(|id| !known.contains(id) && self.material(id).is_none())
        {
            Some(id) => Err(invalid(said(
                "the wing structure has a material that the design does not know: choose another \
                 one",
                format!("there is no material \"{id}\": the materials query lists them"),
            ))),
            None => Ok(()),
        }
    }

    /// Refuses a Wing Structure whose values are only wrong in its wing, as
    /// one is added or edited: a panel the wing does not have, a skin that
    /// leaves nothing of a rib, a spar's end past its panel, two overrides
    /// for one rib. The ribs it names get their places in their stretches
    /// ([`fit::Places`]), by which they are found again. Worked out without
    /// the kernel, so a spar with a path of its own, whose points only an
    /// evaluation gives, is left to that. What a later edit of the wing makes
    /// impossible is no reason to refuse that edit: the structure fails then.
    pub(crate) fn settle_structure(&self, entry: &mut FeatureEntry) -> Result<(), ModelError> {
        let FeatureDef::WingStructure(def) = &mut entry.def else {
            return Ok(());
        };
        let Some(FeatureDef::Wing(wing)) = self.entry(def.source).map(|source| &source.def) else {
            return Err(ModelError::Invalid(NO_WING.to_owned()));
        };
        let Some(structure) = self.structure_in(def, wing).map_err(ModelError::Invalid)? else {
            return Ok(());
        };
        if let Some(rib) = structure.repeated.first() {
            return Err(ModelError::Invalid(ids::repeated(rib)));
        }
        let Places {
            overrides,
            excluded,
        } = &structure.places;
        for (one, place) in def.overrides.iter_mut().zip(overrides) {
            if let Some(place) = place {
                one.keep(place);
            }
        }
        for (group, places) in def.ribs.iter_mut().zip(excluded) {
            for (one, place) in group.exclude.iter_mut().zip(places) {
                if let Some(place) = place {
                    one.keep(place);
                }
            }
        }
        Ok(())
    }

    /// The structure of a definition in the wing as the parameters are now;
    /// None where the wing is none itself, which its own feature tells.
    fn structure_in(
        &self,
        def: &WingStructureDef,
        wing: &WingDef,
    ) -> Result<Option<Structure>, String> {
        ids::check(def, &panel_numbers(wing))?;
        let value = |id: ParamId| {
            self.parameters
                .value(id)
                .ok_or_else(|| "a value of the wing structure is missing".to_owned())
        };
        let Ok(wing) = wing.map_params(&mut |_, id| value(*id)) else {
            return Ok(None);
        };
        let Ok(evaluated) = wing.spec().and_then(|spec| fit::evaluated(&spec)) else {
            return Ok(None);
        };
        let mut values = def.map_params(&mut |_, id| value(*id))?;
        values
            .spars
            .retain(|spar| !matches!(spar.path, SparPathDef::Custom { .. }));
        // Where the root lies is only asked for by those paths.
        let source = Source::new(&wing, SketchFrame::XY, values.sides)?;
        // A skin that ends at a spar with a path of its own waits for it.
        let left = |spar: &String| values.spars.iter().any(|one| one.id == *spar);
        let ends_at = |limit: &Option<ChordLimitDef<f64>>| {
            limit
                .as_ref()
                .and_then(|limit| limit.spar.as_ref())
                .is_none_or(left)
        };
        let known: Vec<bool> = values
            .skins
            .iter()
            .map(|skin| ends_at(&skin.start) && ends_at(&skin.end))
            .collect();
        let mut known = known.into_iter();
        values.skins.retain(|_| known.next().unwrap_or(true));
        if ids::is_empty(&values) {
            return Ok(None);
        }
        // What a sketch's profile looks like only an evaluation gives.
        let settings = Settings::new(
            &values,
            &source.panels,
            &mut |_, _| Ok(Vec::new()),
            &mut |_| Ok(Vec::new()),
        )?;
        let halves: Vec<_> = source.sides.iter().map(|side| side.half).collect();
        let structure = fit::structure(
            &evaluated,
            &source.spec,
            &values,
            &settings,
            &halves,
            &|| false,
        )?;
        Ok(Some(structure))
    }

    /// Makes what goes with the Wing Structures' bodies follow `result`,
    /// the evaluation of this state: their names, folders and components
    /// (see the module docs). `was`: the state and the result before the
    /// edit. Whether features were added or removed: the state is
    /// evaluated again then.
    pub(super) fn follow_wing_structures<S>(
        &mut self,
        was: (&DocState, &Recomputed<S>),
        result: &mut Recomputed<S>,
    ) -> Result<bool, ModelError> {
        if !self
            .features
            .iter()
            .any(|f| matches!(f.def, FeatureDef::WingStructure(_)))
        {
            return Ok(false);
        }
        let (old, last) = was;
        let mut features_changed = self.drop_structure_components(old)?;
        let found: Vec<(FeatureUid, Arc<WingStructureRecord>)> = records(result)
            .map(|(uid, record)| (uid, Arc::clone(record)))
            .collect();
        let assembly = self.assembly.clone();
        for (uid, record) in found {
            let Some(name) = self.entry(uid).map(|entry| entry.name.clone()) else {
                continue;
            };
            let before = record_of(last, uid);
            let old_name = old.entry(uid).map(|entry| entry.name.as_str());
            if old_name == Some(name.as_str()) && before.is_some_and(|before| *before == record) {
                continue;
            }
            self.follow_structure_names(uid, before.map(Arc::as_ref), &record, &result.owners);
            let old_folder = |part: &StructurePart| {
                let before = before?;
                folder_of(old_name?, before, before.part(part.body)?)
            };
            for part in &record.parts {
                self.follow_folder(part.body, old_folder(part), folder_of(&name, &record, part));
            }
            if record.output == StructureOutput::Components {
                features_changed |=
                    self.follow_structure_components(uid, before.map(Arc::as_ref), &record)?;
            }
        }
        if !features_changed && self.assembly != assembly {
            // Names are nothing evaluation reads.
            result.take_alike_assembly(&assembly, &self.assembly);
        }
        Ok(features_changed)
    }

    /// Makes the folders of the wings' bodies follow an edit of the wings
    /// and of their names; `old`: the state before it. A body that the edit
    /// does not change is left as it is, also in a design saved without
    /// these folders.
    pub(super) fn follow_wing_folders(&mut self, old: &DocState) {
        let given = |state: &DocState, uid: FeatureUid| -> Option<(String, BTreeSet<u32>)> {
            let entry = state.entry(uid)?;
            let FeatureDef::Wing(def) = &entry.def else {
                return None;
            };
            let bodies: BTreeSet<u32> = body_numbers(def).into_iter().collect();
            // One body is listed as any other.
            (bodies.len() > 1).then(|| (entry.name.clone(), bodies))
        };
        let wings: Vec<FeatureUid> = self
            .features
            .iter()
            .filter(|f| matches!(f.def, FeatureDef::Wing(_)))
            .map(|f| f.uid)
            .collect();
        for uid in wings {
            let (was, now) = (given(old, uid), given(self, uid));
            if was == now {
                continue;
            }
            let numbers: BTreeSet<u32> = [&was, &now]
                .into_iter()
                .flatten()
                .flat_map(|(_, bodies)| bodies.iter().copied())
                .collect();
            let folder = |given: &Option<(String, BTreeSet<u32>)>, number: u32| {
                given
                    .as_ref()
                    .filter(|(_, bodies)| bodies.contains(&number))
                    .map(|(name, _)| name.clone())
            };
            for number in numbers {
                self.follow_folder(
                    BodyUid::new(uid, number),
                    folder(&was, number),
                    folder(&now, number),
                );
            }
        }
    }

    /// A body in the folder it was given is in the one it is given now.
    fn follow_folder(&mut self, body: BodyUid, was: Option<String>, now: Option<String>) {
        let current = self
            .body_attributes
            .get(&body)
            .and_then(|a| a.folder.as_ref());
        if current != was.as_ref() || was == now {
            return;
        }
        let mut attributes = self.body_attributes.remove(&body).unwrap_or_default();
        attributes.folder = now;
        if !attributes.is_default() {
            self.body_attributes.insert(body, attributes);
        }
    }

    fn follow_structure_names(
        &mut self,
        uid: FeatureUid,
        before: Option<&WingStructureRecord>,
        record: &WingStructureRecord,
        owners: &BTreeMap<BodyUid, ComponentUid>,
    ) {
        let Some(def) = self.wing_structure(uid) else {
            return;
        };
        let follows = |body: BodyUid| {
            let by_formula = self.name_formulas.bodies.contains_key(&body);
            !by_formula
                && self.body_names.get(&body).is_none_or(|name| {
                    is_default_body_name(name)
                        || match before.and_then(|before| before.part(body)) {
                            Some(part) => numbered_from(name, &part.name),
                            None => given_by(def, body, name),
                        }
                })
        };
        let given: Vec<&StructurePart> = record
            .parts
            .iter()
            .filter(|part| follows(part.body))
            .collect();
        let following: BTreeSet<BodyUid> = given.iter().map(|part| part.body).collect();
        let gone: BTreeSet<BodyUid> = before
            .into_iter()
            .flat_map(|before| &before.parts)
            .map(|part| part.body)
            .filter(|body| record.part(*body).is_none() && follows(*body))
            .collect();
        let component = self.entry(uid).map(|entry| entry.component);
        let mut taken: BTreeSet<String> = self
            .body_names
            .iter()
            .filter(|(body, _)| !following.contains(body) && !gone.contains(body))
            .filter(|(body, _)| body.feature == uid || owners.get(body).copied() == component)
            .map(|(_, name)| name.clone())
            .collect();
        let names: Vec<(BodyUid, String)> = given
            .into_iter()
            .map(|part| (part.body, unique_name(&part.name, &mut taken)))
            .collect();
        self.body_names.retain(|body, _| !gone.contains(body));
        self.body_names.extend(names);
    }

    /// The `component_from_bodies` features that move one body of the
    /// structure `uid` each, with that body.
    fn structure_makers(&self, uid: FeatureUid) -> Vec<(FeatureUid, BodyUid)> {
        self.features
            .iter()
            .filter_map(|f| match &f.def {
                FeatureDef::ComponentFromBodies(c) => match c.bodies.as_slice() {
                    [body] if body.feature == uid => Some((f.uid, *body)),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }

    /// Removes `makers` with the components they made; refused while one
    /// has something of its own in it.
    fn remove_structure_makers(&mut self, makers: &BTreeSet<FeatureUid>) -> Result<(), ModelError> {
        for maker in makers {
            if let Some(made) = self.assembly.created_by(*maker)
                && (self.features.iter().any(|f| f.component == made)
                    || self.assembly.children(made).next().is_some()
                    || self.has_drawings(made))
            {
                return Err(invalid(format!(
                    "{} has features, components or drawings of its own and would go with its \
                     body: delete them first",
                    self.assembly.name(made)
                )));
            }
        }
        if !makers.is_empty() {
            self.remove_features(makers);
        }
        Ok(())
    }

    /// The components of a structure that no longer gives components go;
    /// `old`: the state before the edit. Whether any did.
    fn drop_structure_components(&mut self, old: &DocState) -> Result<bool, ModelError> {
        let turned: Vec<FeatureUid> = self
            .features
            .iter()
            .filter(|f| {
                matches!(&f.def, FeatureDef::WingStructure(def)
                    if def.output != StructureOutput::Components)
                    && old
                        .wing_structure(f.uid)
                        .is_some_and(|def| def.output == StructureOutput::Components)
            })
            .map(|f| f.uid)
            .collect();
        let mut dropped = false;
        for uid in turned {
            let makers: BTreeSet<FeatureUid> = self
                .structure_makers(uid)
                .into_iter()
                .map(|(maker, _)| maker)
                .collect();
            self.remove_structure_makers(&makers)?;
            dropped |= !makers.is_empty();
        }
        Ok(dropped)
    }

    /// A component for each body of the structure `uid` and none for one
    /// that is gone, each named after its body. Whether features changed.
    fn follow_structure_components(
        &mut self,
        uid: FeatureUid,
        before: Option<&WingStructureRecord>,
        record: &WingStructureRecord,
    ) -> Result<bool, ModelError> {
        let makers = self.structure_makers(uid);
        let gone: BTreeSet<FeatureUid> = makers
            .iter()
            .filter(|(_, body)| record.part(*body).is_none())
            .map(|(maker, _)| *maker)
            .collect();
        self.remove_structure_makers(&gone)?;
        // The components that go by their body's old name take its new one:
        // first out of each other's way.
        let mut renamed = Vec::new();
        for (maker, body) in makers.iter().filter(|(maker, _)| !gone.contains(maker)) {
            let (Some(now), Some(was)) = (
                record.part(*body),
                before.and_then(|before| before.part(*body)),
            ) else {
                continue;
            };
            let Some(made) = self.assembly.created_by(*maker) else {
                continue;
            };
            if now.name != was.name && numbered_from(&self.assembly.name(made), &was.name) {
                renamed.push((made, now.name.as_str()));
            }
        }
        for (made, _) in &renamed {
            if let Some(c) = self.assembly.component_mut(*made) {
                c.name = made.to_string();
            }
        }
        for (made, name) in renamed {
            self.name_component(made, name);
        }
        let known: BTreeSet<BodyUid> = makers.iter().map(|(_, body)| *body).collect();
        let Some((component, first)) = self
            .entry(uid)
            .map(|entry| entry.component)
            .zip(self.position(uid))
        else {
            return Ok(!gone.is_empty());
        };
        // After the structure and the components already made for it.
        let mut position = self
            .structure_makers(uid)
            .iter()
            .filter_map(|(maker, _)| self.position(*maker))
            .chain([first])
            .max()
            .unwrap_or(first);
        let mut added = false;
        for part in record.parts.iter().filter(|p| !known.contains(&p.body)) {
            position += 1;
            let marker = self.marker;
            self.marker = position;
            let def =
                FeatureDef::<ValueInput>::ComponentFromBodies(ComponentFromBodiesDef::new(vec![
                    part.body,
                ]));
            let made = self.add_feature_in(&def, None, component);
            self.marker = match &made {
                Ok(_) if marker >= position => marker + 1,
                _ => marker,
            };
            if let Some(made) = self.assembly.created_by(made?.uid) {
                self.name_component(made, &part.name);
            }
            added = true;
        }
        Ok(added || !gone.is_empty())
    }

    fn name_component(&mut self, component: ComponentUid, name: &str) {
        let free = self.free_component_name(name);
        if let Some(c) = self.assembly.component_mut(component) {
            c.name = free;
        }
    }
}

/// `state` with the materials that its Wing Structures give their bodies
/// written as the bodies' own, for a design that is read into another one:
/// `result` is its evaluation. A body's own goes first when the design knows
/// it, as in [`Document::material_holder`].
pub(super) fn with_materials<'a, S>(
    state: &'a DocState,
    result: &Recomputed<S>,
) -> Cow<'a, DocState> {
    let given: Vec<(BodyUid, String)> = records(result)
        .flat_map(|(_, record)| &record.parts)
        .filter(|part| {
            state
                .body_attributes
                .get(&part.body)
                .and_then(|a| a.material.as_deref())
                .and_then(|id| state.material(id))
                .is_none()
        })
        .filter_map(|part| Some((part.body, part.material.clone()?)))
        .filter(|(_, id)| state.material(id).is_some())
        .collect();
    if given.is_empty() {
        return Cow::Borrowed(state);
    }
    let mut state = state.clone();
    for (body, material) in given {
        state.body_attributes.entry(body).or_default().material = Some(material);
    }
    Cow::Owned(state)
}

/// A structure worked out for a query, without its bodies.
#[derive(Debug, Clone)]
pub struct StructureFit {
    pub structure: Structure,
    /// The numbers of the wing's panels, from the root.
    pub panels: Vec<u32>,
    /// Where each of its halves lies, in its component's coordinates.
    pub sites: Vec<Site>,
}

impl<K: Kernel> Document<K> {
    /// Works out the structure that a definition's values give in its wing
    /// as it is at the marker: what its bodies are made of, before there are
    /// any. The definition need not be a feature. An error says which spar
    /// or rib group it is about, where it is about one.
    pub fn wing_structure_fit(
        &self,
        values: &WingStructureDef<f64>,
    ) -> Result<StructureFit, Refusal> {
        let entry = self
            .feature(values.source)
            .ok_or_else(|| NO_WING.to_owned())?;
        let FeatureDef::Wing(wing) = &entry.def else {
            return Err(NO_WING.to_owned().into());
        };
        let frame = self
            .feature_result(values.source)
            .filter(|result| result.status.is_ok())
            .and_then(|result| result.output.as_ref()?.extras.wing_frame)
            .ok_or_else(|| {
                format!(
                    "the wing structure needs {}, which has no result",
                    entry.name
                )
            })?;
        let wing = wing.map_params(&mut |_, id| {
            self.parameters()
                .value(*id)
                .ok_or_else(|| "a value of the wing is missing".to_owned())
        })?;
        let source = Source::new(&wing, frame, values.sides)?;
        let settings = Settings::new(
            values,
            &source.panels,
            &mut |_, path| self.spar_path(&source.frame, path),
            &mut |profile| {
                let output = self.sketch_output(profile.sketch).ok_or(
                    "the sketch of a section or an opening of the wing structure has no result",
                )?;
                let region = output.resolved(&profile.region).ok_or(
                    "the sketch no longer has the closed profile that a section or an opening of \
                     the wing structure is: choose it again",
                )?;
                outline_of(std::slice::from_ref(region))
            },
        )?;
        let wing = fit::evaluated(&source.spec)?;
        let halves: Vec<_> = source.sides.iter().map(|side| side.half).collect();
        let structure = fit::structure(&wing, &source.spec, values, &settings, &halves, &|| {
            self.kernel().stop_requested()
        })?;
        Ok(StructureFit {
            structure,
            sites: source.sites(),
            panels: source.panels,
        })
    }

    /// The points of a spar's own path at the marker, in the coordinates of
    /// the wing whose root lies at `root`.
    fn spar_path(&self, root: &SketchFrame, path: &CurvePath) -> Result<Vec<[f64; 3]>, String> {
        let curves = if let Some(sketch) = path.curve_sketch() {
            let entry = self
                .feature(sketch)
                .ok_or("the sketch of a spar's path is not there")?;
            path.resolve_from(&SketchResult {
                def: &entry.def,
                name: &entry.name,
                planar: self.sketch_output(sketch),
                spatial: self.spatial_sketch(sketch),
            })?
        } else if let CurvePath::Path(PathRef::FeatureCurve(feature)) = path {
            self.feature_curve(*feature)
                .ok_or("the curve of a spar's path has no result")?
                .to_vec()
        } else {
            // Edges: as a structure evaluated with them, or the one in a
            // panel's preview, found them.
            return records(&self.result)
                .chain(self.preview.iter().flat_map(|p| records(&p.result)))
                .flat_map(|(_, record)| &record.paths)
                .filter(|record| record.path == *path)
                .last()
                .map(|record| record.points.clone())
                .ok_or_else(|| {
                    "the path of a spar runs along edges, which are found when the wing \
                     structure is made or previewed"
                        .to_owned()
                });
        };
        Ok(path_points(root, &curves).0)
    }

    /// What the last evaluation of the Wing Structure `uid` made; None
    /// without a result.
    pub fn wing_structure_record(&self, uid: FeatureUid) -> Option<&Arc<WingStructureRecord>> {
        let result = self.feature_result(uid)?;
        if !result.status.is_ok() {
            return None;
        }
        result.output.as_ref()?.extras.wing_structure.as_ref()
    }

    /// What a body is of the Wing Structure that made it.
    pub fn structure_part(&self, body: BodyUid) -> Option<&StructurePart> {
        self.wing_structure_record(body.feature)?.part(body)
    }

    /// The material the Wing Structure that made a body gives it.
    pub(super) fn structure_material(&self, body: BodyUid) -> Option<&Material> {
        self.structure_part(body)?
            .material
            .as_deref()
            .and_then(|id| self.material(id))
    }

    /// Whether a body is the outer shape of a wing that only shows where
    /// its structure is: a computed Wing Structure uses its Wing as a
    /// reference. Masses, bills of materials and what is written without
    /// naming bodies leave it out, shown or not: its volume is the
    /// structure's and the air's. So is such a wing of a linked design: its
    /// structure comes with it. A copy of it is one beside a copy of a body
    /// of the structure, and a body as any other alone (mitcad#7391).
    pub fn is_reference_body(&self, body: BodyUid) -> bool {
        is_reference(&self.state, &self.result, body)
    }

    /// The name of the Wing Structure of this design that the body is the
    /// reference of; None for any other body, and for a wing that came from
    /// a linked design or is a copy.
    pub fn reference_structure(&self, body: BodyUid) -> Option<&str> {
        let (structure, _) = records(&self.result).find(|(_, record)| {
            record.source == body.feature && record.source_use == SourceUse::Reference
        })?;
        Some(self.state.entry(structure)?.name.as_str())
    }

    /// The base bodies made of the bodies `sources` of this design, one of
    /// each, are only references where those are.
    #[doc(hidden)]
    pub fn keep_references(
        &self,
        bodies: &mut [BaseBody],
        sources: impl IntoIterator<Item = BodyUid>,
    ) {
        let marks = sources.into_iter().map(|source| {
            let component = self.state.entry(source.feature)?.component;
            let path =
                crate::links::first_path(&self.state.assembly, component, None).unwrap_or_default();
            wing_mark(&self.state, &self.result, source, &path)
        });
        mark_wings(bodies, marks);
    }

    /// The bodies at the marker that are only references
    /// ([`Self::is_reference_body`]).
    pub fn reference_wing_bodies(&self) -> Vec<BodyUid> {
        self.result
            .bodies
            .keys()
            .copied()
            .filter(|uid| self.is_reference_body(*uid))
            .collect()
    }

    /// The bodies at the marker that the whole design counts: without the
    /// references and without what a Remove Component step took out
    /// ([`Document::live_bodies`]).
    pub fn physical_bodies(&self) -> Vec<BodyView<'_, K::Shape>> {
        let mut bodies = self.live_bodies();
        bodies.retain(|body| !self.is_reference_body(body.uid));
        bodies
    }

    /// The bodies of a component without the references.
    pub fn physical_component_bodies(&self, component: ComponentUid) -> Vec<BodyUid> {
        let mut bodies = self.component_bodies(component);
        bodies.retain(|body| !self.is_reference_body(*body));
        bodies
    }

    /// The placements within the occurrence `path` without the references;
    /// with them where it places nothing else, as naming it then names them.
    pub fn physical_instances_in(&self, path: &[OccurrenceUid]) -> Vec<InstanceView> {
        let mut inside = self.instances();
        inside.retain(|i| i.path.starts_with(path));
        self.leave_references(&mut inside);
        inside
    }

    /// Takes the references out of `placed` unless there is nothing else;
    /// the bodies taken out.
    pub(super) fn leave_references(&self, placed: &mut Vec<InstanceView>) -> BTreeSet<BodyUid> {
        let references: BTreeSet<BodyUid> = placed
            .iter()
            .map(|i| i.body)
            .filter(|body| self.is_reference_body(*body))
            .collect();
        if placed.iter().all(|i| references.contains(&i.body)) {
            return BTreeSet::new();
        }
        placed.retain(|i| !references.contains(&i.body));
        references
    }
}
