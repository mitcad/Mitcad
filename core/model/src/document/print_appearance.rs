// SPDX-License-Identifier: MIT
//! A body's print appearance (mitcad#6169, 3D Print › Print Appearance):
//! that the height images of its faces' appearances come into the print as
//! relief, how deep and how fine, on which faces, and which kinds of
//! features stay smooth. Kept with the body's other attributes
//! (`BodyAttributes::print_appearance`, `bodies.rs`), so it is saved, undone
//! and copied with the body and is no step of the timeline. Setting it
//! recomputes nothing: the relief is made on the body's mesh when a 3D
//! print export asks for it (`exchange/print_textures.rs`).
//!
//! - **Faces.** All faces of the body but some (`all_but`, so a face a
//!   later edit makes has relief too), or only some (`only`); the faces by
//!   their topological names as assigned, found at the marker as a face
//!   appearance's are, so they follow the body's edits.
//! - **What stays smooth** (`exclude`) is decided when the relief is made,
//!   by the features that made a face ([`name_kinds`]) through patterns,
//!   mirrors and splits, by the geometry of holes and by where the body
//!   lies on the print bed.
//! - **Copies.** A body made from another (a pattern's copy) without a
//!   setting of its own prints as that one, as it takes its appearance
//!   (`made_from.rs`). A linked design's body takes its source's until one
//!   is set on it here; its features stay in the source, so what they made
//!   comes along by face ([`PrintAppearance::kinds`]).
//! - A depth of 0 is no relief; it is kept only where the body would take
//!   another's relief without it.

use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use super::linked_looks::{PartFace, SourceLook};
use super::{DocState, Document, ModelError, invalid};
use crate::copied_faces::{carries, copied, copiers, same_face};
use crate::exchange::BodyKind;
use crate::features::FeatureDef;
use crate::features::renamed::faces_found;
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::topo::FaceName;

/// The greatest depth of the relief, mm.
pub const MAX_PRINT_DEPTH: f64 = 20.0;
/// The finest and the coarsest detail, mm.
pub const PRINT_DETAIL: (f64, f64) = (0.05, 10.0);
/// The detail at first, mm: a common nozzle's width.
pub const DEFAULT_PRINT_DETAIL: f64 = 0.4;

/// A kind of faces that print smooth when it is left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrintSmooth {
    /// The faces of Hole features, and hollow cylinders and cones that go
    /// half way round their axis or more, whatever made them.
    Holes,
    /// Modelled threads, and faces with a cosmetic one.
    Threads,
    /// Gears, pulleys, printable bearings and shaft splines.
    MachineElements,
    /// Snap fits, lips and grooves, finger joints, mortises and tenons,
    /// T-nut slots and wood joints.
    FitsAndJoints,
    /// The faces the body lies on on the print bed.
    PrintBedFace,
    /// Fillets and chamfers.
    FilletsAndChamfers,
    /// Embosses.
    Emboss,
}

impl PrintSmooth {
    pub const ALL: [Self; 7] = [
        Self::Holes,
        Self::Threads,
        Self::MachineElements,
        Self::FitsAndJoints,
        Self::PrintBedFace,
        Self::FilletsAndChamfers,
        Self::Emboss,
    ];

    /// Those left out at first.
    pub fn defaults() -> BTreeSet<Self> {
        Self::ALL[..5].iter().copied().collect()
    }

    /// As the commands and the file name it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Holes => "holes",
            Self::Threads => "threads",
            Self::MachineElements => "machine_elements",
            Self::FitsAndJoints => "fits_and_joints",
            Self::PrintBedFace => "print_bed_face",
            Self::FilletsAndChamfers => "fillets_and_chamfers",
            Self::Emboss => "emboss",
        }
    }

    /// The kind of the faces a feature makes; None for the others.
    fn of_feature(def: &FeatureDef) -> Option<Self> {
        match def {
            FeatureDef::Hole(_) => Some(Self::Holes),
            FeatureDef::Thread(_) | FeatureDef::ThreadConversion(_) => Some(Self::Threads),
            FeatureDef::Gear(_)
            | FeatureDef::Pulley(_)
            | FeatureDef::PrintableBearing(_)
            | FeatureDef::ShaftSpline(_)
            | FeatureDef::ShaftGroove(_) => Some(Self::MachineElements),
            FeatureDef::SnapFit(_)
            | FeatureDef::Lip(_)
            | FeatureDef::Groove(_)
            | FeatureDef::FingerJoint(_)
            | FeatureDef::MortiseTenon(_)
            | FeatureDef::TNutSlot(_)
            | FeatureDef::WoodJoint(_) => Some(Self::FitsAndJoints),
            FeatureDef::Fillet(_) | FeatureDef::Chamfer(_) => Some(Self::FilletsAndChamfers),
            FeatureDef::Emboss(_) => Some(Self::Emboss),
            _ => None,
        }
    }
}

/// Which faces [`PrintAppearance::faces`] names.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrintFaceScope {
    /// Those without relief: all others have it.
    #[default]
    AllBut,
    /// Those with relief.
    Only,
}

fn default_detail() -> f64 {
    DEFAULT_PRINT_DETAIL
}

fn is_all_but(scope: &PrintFaceScope) -> bool {
    *scope == PrintFaceScope::AllBut
}

/// A body's print appearance (see the module). Read and written by the
/// commands, the queries and the design file alike.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrintAppearance {
    /// How far the height image's white stands above its black, mm.
    pub depth: f64,
    /// The step of the grid the faces are cut into, mm: the triangles'
    /// legs.
    #[serde(default = "default_detail")]
    pub detail: f64,
    #[serde(default, skip_serializing_if = "is_all_but")]
    pub scope: PrintFaceScope,
    /// Faces by their topological names as assigned (canonical text).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub faces: BTreeSet<String>,
    #[serde(default = "PrintSmooth::defaults")]
    pub exclude: BTreeSet<PrintSmooth>,
    /// Faces whose features this design does not have (a linked design's,
    /// a body pasted without them): what made them, by the face's name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub kinds: BTreeMap<String, BTreeSet<PrintSmooth>>,
    /// Given by the linked design the body comes from, not set here.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub linked: bool,
}

/// (Its numbers are finite: [`PrintAppearance::check`].)
impl Eq for PrintAppearance {}

impl Default for PrintAppearance {
    fn default() -> Self {
        Self {
            depth: 0.0,
            detail: DEFAULT_PRINT_DETAIL,
            scope: PrintFaceScope::AllBut,
            faces: BTreeSet::new(),
            exclude: PrintSmooth::defaults(),
            kinds: BTreeMap::new(),
            linked: false,
        }
    }
}

impl PrintAppearance {
    /// Whether it gives any relief.
    pub fn is_on(&self) -> bool {
        self.depth > 0.0
    }

    /// Why it cannot be kept; its faces' names made canonical.
    pub fn check(&mut self) -> Result<(), String> {
        if !(0.0..=MAX_PRINT_DEPTH).contains(&self.depth) {
            return Err(format!(
                "the depth of a print appearance is from 0 to {MAX_PRINT_DEPTH} mm"
            ));
        }
        let (finest, coarsest) = PRINT_DETAIL;
        if !(finest..=coarsest).contains(&self.detail) {
            return Err(format!(
                "the detail of a print appearance is from {finest} to {coarsest} mm"
            ));
        }
        // No negative zero, which would be another number in the file.
        self.depth += 0.0;
        let canonical = |face: &String| {
            FaceName::from_str(face)
                .map(|name| name.to_string())
                .map_err(|e| e.to_string())
        };
        self.faces = self.faces.iter().map(canonical).collect::<Result<_, _>>()?;
        self.kinds = self
            .kinds
            .iter()
            .map(|(face, kinds)| Ok((canonical(face)?, kinds.clone())))
            .collect::<Result<_, String>>()?;
        Ok(())
    }

    /// With the faces it names changed by `rename` (a copy's of a body, a
    /// feature's under another uid); one it gives None for is dropped.
    #[doc(hidden)]
    pub fn renamed(&self, rename: impl Fn(&str) -> Option<String>) -> Self {
        Self {
            faces: self.faces.iter().filter_map(|f| rename(f)).collect(),
            kinds: self
                .kinds
                .iter()
                .filter_map(|(f, kinds)| Some((rename(f)?, kinds.clone())))
                .collect(),
            ..self.clone()
        }
    }
}

/// A body's print appearance with its faces by their place among the
/// body's faces instead of their names: for a copy whose faces are named
/// anew and whose features are left behind.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PlacedPrintAppearance {
    /// Without faces and kinds.
    setting: PrintAppearance,
    /// The faces it names, and those of a kind.
    faces: BTreeSet<u32>,
    kinds: BTreeMap<u32, BTreeSet<PrintSmooth>>,
    /// The faces' names on the body, for a derived part's.
    names: BTreeMap<u32, PartFace>,
}

impl PlacedPrintAppearance {
    /// The setting with each face named by `name`.
    pub(crate) fn named(&self, name: impl Fn(u32) -> Option<String>) -> PrintAppearance {
        PrintAppearance {
            faces: self.faces.iter().filter_map(|f| name(*f)).collect(),
            kinds: self
                .kinds
                .iter()
                .filter_map(|(f, kinds)| Some((name(*f)?, kinds.clone())))
                .collect(),
            ..self.setting.clone()
        }
    }

    /// Each face's name on the source's body, to change (a square end's
    /// face of a part cut to length).
    pub(crate) fn part_faces_mut(&mut self) -> impl Iterator<Item = &mut PartFace> {
        self.names.values_mut()
    }

    /// The setting with the faces' names on the body it is of.
    pub(crate) fn own(&self) -> PrintAppearance {
        self.named(|face| match self.names.get(&face)? {
            PartFace::Named(name) => Some(name.to_string()),
            PartFace::End(_) => None,
        })
    }

    /// The face's name on the source's body.
    pub(crate) fn part_face(&self, face: u32) -> Option<&PartFace> {
        self.names.get(&face)
    }
}

/// The names of a body's faces, in the kernel's order.
#[doc(hidden)]
pub type FaceNames = Vec<Vec<FaceName>>;

/// The faces' names that are face names.
fn names_of(faces: &[crate::kernel::FaceInfo]) -> FaceNames {
    faces
        .iter()
        .map(|face| {
            face.names
                .iter()
                .filter_map(|n| FaceName::from_str(n).ok())
                .collect()
        })
        .collect()
}

/// The names with, for a copy's faces, those of the faces they were copied
/// from: a copy that prints as the body it was made from finds that body's
/// faces so.
fn with_originals(names: &FaceNames) -> FaceNames {
    names
        .iter()
        .map(|names| {
            let mut all = names.clone();
            for name in names {
                let mut at = name;
                while let Some(inner) = copied(at) {
                    all.push(inner.clone());
                    at = inner;
                }
            }
            all
        })
        .collect()
}

/// What made each face, by its names and the features of `state`: the kind
/// of the feature that made it or the face it is a copy of, and Threads for
/// a face with a cosmetic thread and the copies that carry it.
fn name_kinds(state: &DocState, names: &FaceNames) -> Vec<BTreeSet<PrintSmooth>> {
    let def = |uid: FeatureUid| state.entry(uid).map(|entry| &entry.def);
    // The faces cosmetic threads are on, by the thread.
    let mut threaded: Vec<(FeatureUid, &FaceName)> = Vec::new();
    for entry in state.features.iter().take(state.marker) {
        if let FeatureDef::Thread(thread) = &entry.def
            && !thread.modeled
            && !entry.suppressed
        {
            threaded.extend(thread.faces.iter().map(|f| (entry.uid, &f.face)));
        }
    }
    let of = |name: &FaceName, kinds: &mut BTreeSet<PrintSmooth>| {
        let mut at = Some(name);
        while let Some(face) = at {
            if let Some(made) = def(face.feature) {
                kinds.extend(PrintSmooth::of_feature(made));
                if matches!(made, FeatureDef::Hole(hole) if hole.thread.is_some())
                    && (face.role.ends_with(".wall") || face.role.contains("thread"))
                {
                    kinds.insert(PrintSmooth::Threads);
                }
            }
            at = copied(face);
        }
        let carried = threaded.iter().any(|(thread, original)| {
            same_face(name, original)
                || copiers(name, original).is_some_and(|by| {
                    by.iter()
                        .all(|c| carries(&def, &|uid| state.position(uid), *c, *thread))
                })
        });
        if carried {
            kinds.insert(PrintSmooth::Threads);
        }
    };
    names
        .iter()
        .map(|names| {
            let mut kinds = BTreeSet::new();
            for name in names {
                of(name, &mut kinds);
            }
            kinds
        })
        .collect()
}

/// Which faces a setting names, and what made each face: by the features
/// of `state` and by what the setting knows of features left behind.
fn faces_of(
    state: &DocState,
    setting: &PrintAppearance,
    names: &FaceNames,
    inherited: bool,
) -> (BTreeSet<usize>, Vec<BTreeSet<PrintSmooth>>) {
    let originals = inherited.then(|| with_originals(names));
    let find = originals.as_ref().unwrap_or(names);
    let found = |face: &String| -> Vec<usize> {
        FaceName::from_str(face)
            .map(|name| {
                faces_found(find, &name)
                    .into_iter()
                    .map(|(i, _)| i)
                    .collect()
            })
            .unwrap_or_default()
    };
    let named = setting.faces.iter().flat_map(found).collect();
    let mut kinds = name_kinds(state, names);
    for (face, known) in &setting.kinds {
        for i in found(face) {
            kinds[i].extend(known);
        }
    }
    (named, kinds)
}

/// The setting of `body` in `state` with its faces by place: its own, or
/// that of the nearest body of `chain` (the body, then those it was made
/// from) that has one; None without relief.
fn placed<K: Kernel>(
    kernel: &K,
    state: &DocState,
    chain: &[BodyUid],
    shape: &K::Shape,
) -> Option<PlacedPrintAppearance> {
    let (at, setting) = chain.iter().enumerate().find_map(|(i, b)| {
        let setting = state.body_attributes.get(b)?.print_appearance.as_ref()?;
        Some((i, setting))
    })?;
    if !setting.is_on() {
        return None;
    }
    let names = names_of(&kernel.faces(shape).ok()?);
    let (named, kinds) = faces_of(state, setting, &names, at > 0);
    let place = |i: usize| u32::try_from(i).unwrap_or(u32::MAX);
    let faces: BTreeSet<u32> = named.into_iter().map(place).collect();
    let kinds: BTreeMap<u32, BTreeSet<PrintSmooth>> = kinds
        .into_iter()
        .enumerate()
        .filter(|(_, kinds)| !kinds.is_empty())
        .map(|(i, kinds)| (place(i), kinds))
        .collect();
    let names = names
        .iter()
        .enumerate()
        .map(|(i, names)| (place(i), names))
        .filter(|(i, _)| faces.contains(i) || kinds.contains_key(i))
        .filter_map(|(i, names)| Some((i, PartFace::Named(names.first()?.clone()))))
        .collect();
    Some(PlacedPrintAppearance {
        setting: PrintAppearance {
            faces: BTreeSet::new(),
            kinds: BTreeMap::new(),
            linked: false,
            ..setting.clone()
        },
        faces,
        kinds,
        names,
    })
}

/// Whether any body of a design has a print appearance: its linked bodies
/// then count their faces.
pub(super) fn has_print_appearances(source: &DocState) -> bool {
    source.body_attributes.values().any(|a| {
        a.print_appearance
            .as_ref()
            .is_some_and(PrintAppearance::is_on)
    })
}

/// Adds to `look` (what the design `source` gives its body) the body's
/// print appearance there. `chain`: the body and those it was made from;
/// `shape`: its shape in the source, whose faces are in the order the
/// linked body's take.
pub(super) fn add_print_appearance<K: Kernel>(
    kernel: &K,
    source: &DocState,
    chain: &[BodyUid],
    shape: &K::Shape,
    look: &mut SourceLook,
) {
    if !has_print_appearances(source) {
        return;
    }
    if look.faces == 0 {
        look.faces = kernel
            .faces(shape)
            .map_or(0, |f| u32::try_from(f.len()).unwrap_or(u32::MAX));
    }
    look.print_appearance = placed(kernel, source, chain, shape);
}

/// A linked body takes the print appearance its source gives it now, in
/// place of what the source gave before; one set on it in this design
/// stays.
pub(super) fn take_print_appearance(
    attributes: &mut super::BodyAttributes,
    given: Option<PrintAppearance>,
) {
    if attributes
        .print_appearance
        .as_ref()
        .is_none_or(|a| a.linked)
    {
        attributes.print_appearance = given.map(|a| PrintAppearance { linked: true, ..a });
    }
}

/// A body's print appearance at the marker, and which of its faces it is
/// for.
#[derive(Debug, Clone, PartialEq)]
pub struct PrintAppearanceFaces {
    pub setting: PrintAppearance,
    /// Whether each face has relief as picked, before anything is left
    /// out; in the kernel's order.
    pub picked: Vec<bool>,
    /// What made each face, as far as its names say.
    pub kinds: Vec<BTreeSet<PrintSmooth>>,
    /// The faces' names.
    pub names: FaceNames,
}

impl PrintAppearanceFaces {
    /// The faces with this name, by their place.
    pub(crate) fn with_name(&self, name: &str) -> Vec<usize> {
        let Ok(name) = FaceName::from_str(name) else {
            return Vec::new();
        };
        (0..self.names.len())
            .filter(|&i| self.names[i].contains(&name))
            .collect()
    }

    /// The faces the setting names as the body has them now, each by one
    /// name.
    pub fn named(&self) -> BTreeSet<String> {
        let wanted = self.setting.scope == PrintFaceScope::Only;
        self.picked
            .iter()
            .zip(&self.names)
            .filter(|(picked, _)| **picked == wanted)
            .filter_map(|(_, names)| names.first().map(ToString::to_string))
            .collect()
    }
}

impl<K: Kernel> Document<K> {
    /// A body's print appearance: its own, else that of the nearest body it
    /// was made from that has one (then true); None without relief.
    pub fn print_appearance(&self, uid: BodyUid) -> Option<(&PrintAppearance, bool)> {
        self.made_chain(uid)
            .into_iter()
            .enumerate()
            .find_map(|(i, b)| {
                let setting = self
                    .state
                    .body_attributes
                    .get(&b)?
                    .print_appearance
                    .as_ref()?;
                Some((setting, i > 0))
            })
            .filter(|(setting, _)| setting.is_on())
    }

    /// The faces of a body `setting` is for at the marker; `inherited`: the
    /// setting is that of a body this one was made from.
    pub fn print_appearance_faces(
        &self,
        uid: BodyUid,
        setting: &PrintAppearance,
        inherited: bool,
    ) -> Result<PrintAppearanceFaces, ModelError> {
        let shape = self
            .body_shape(uid)
            .ok_or_else(|| invalid(format!("body {uid} does not exist at the timeline marker")))?;
        let listed = self
            .kernel()
            .faces(shape)
            .map_err(|e| invalid(format!("{}: {e}", self.body_name(uid))))?;
        let names = names_of(&listed);
        let mut setting = setting.clone();
        // What the body knows of features left behind counts whatever is
        // asked.
        if let Some(own) = self
            .state
            .body_attributes
            .get(&uid)
            .and_then(|a| a.print_appearance.as_ref())
        {
            for (face, kinds) in &own.kinds {
                setting.kinds.entry(face.clone()).or_default().extend(kinds);
            }
        }
        let (named, kinds) = faces_of(&self.state, &setting, &names, inherited);
        let picked = (0..names.len())
            .map(|i| named.contains(&i) == (setting.scope == PrintFaceScope::Only))
            .collect();
        Ok(PrintAppearanceFaces {
            setting,
            picked,
            kinds,
            names,
        })
    }

    /// Sets a body's print appearance (mitcad#6169): one undo step that
    /// recomputes nothing, none when nothing changes. Its faces are faces
    /// of the body at the marker. A depth of 0 takes the relief away, that
    /// of a body it was made from or of its linked design too; None takes
    /// the body's own setting away.
    pub fn set_print_appearance(
        &mut self,
        uid: BodyUid,
        setting: Option<PrintAppearance>,
    ) -> Result<(), ModelError> {
        let shape = self
            .body_shape(uid)
            .ok_or_else(|| invalid(format!("body {uid} does not exist at the timeline marker")))?;
        let mut attributes = self.body_attributes(uid);
        let was = attributes.print_appearance.take();
        let kinds = was.as_ref().map(|a| a.kinds.clone()).unwrap_or_default();
        if let Some(mut setting) = setting {
            setting.check().map_err(invalid)?;
            setting.linked = false;
            setting.kinds = kinds;
            if setting.is_on() {
                if !matches!(self.kernel().body_kind(shape), Ok(BodyKind::Solid) | Err(_)) {
                    return Err(invalid(format!(
                        "{} is no solid body: only solid bodies have a print appearance",
                        self.body_name(uid)
                    )));
                }
                let listed = self
                    .kernel()
                    .faces(shape)
                    .map_err(|e| invalid(format!("{}: {e}", self.body_name(uid))))?;
                let names = names_of(&listed);
                for face in &setting.faces {
                    let name = FaceName::from_str(face).map_err(|e| invalid(e.to_string()))?;
                    if faces_found(&names, &name).is_empty() {
                        return Err(invalid(format!(
                            "a face picked for the print appearance is not on {}",
                            self.body_name(uid)
                        )));
                    }
                }
                attributes.print_appearance = Some(setting);
            } else {
                // Kept off where the body would take another's relief.
                let given = was.is_some_and(|a| a.linked || !a.kinds.is_empty() || !a.is_on())
                    || self.made_chain(uid).iter().skip(1).any(|b| {
                        self.state
                            .body_attributes
                            .get(b)
                            .is_some_and(|a| a.print_appearance.is_some())
                    });
                if given {
                    attributes.print_appearance = Some(PrintAppearance {
                        kinds: setting.kinds,
                        ..PrintAppearance::default()
                    });
                }
            }
        }
        let on = attributes
            .print_appearance
            .as_ref()
            .is_some_and(PrintAppearance::is_on);
        let verb = if on {
            "Set Print Appearance of"
        } else {
            "Clear Print Appearance of"
        };
        self.set_attributes_with(uid, verb, attributes, false)
    }

    /// A body's print appearance with its faces by place, for a copy whose
    /// faces are named anew ([`PlacedPrintAppearance`]).
    pub(crate) fn placed_print_appearance(&self, uid: BodyUid) -> Option<PlacedPrintAppearance> {
        let shape = self.body_shape(uid)?;
        placed(self.kernel(), &self.state, &self.made_chain(uid), shape)
    }
}
