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
//!   lies on the print bed. The faces a pattern or mirror of a cosmetic
//!   Thread feature alone put the thread on tell of it by no name: they are
//!   those it kept with its result (`Output::placed_threads`, mitcad#6744).
//!   What a repeated thread makes at a copy is named by the pattern or
//!   mirror and tells of the thread by its role (mitcad#6746), as what a
//!   repeated fillet or chamfer makes tells of that (mitcad#6749). A sheet
//!   and its copy may have walls of one name: a cosmetic thread counts on the
//!   wall of the body it was put on, and on the copies made of that
//!   (mitcad#7886). A modelled
//!   thread's crests may be pieces of the face it is cut into, with its name:
//!   they are found on the print's mesh (`mesh_tools/thread_crests.rs`,
//!   mitcad#6749), beside the grooves these kinds tell.
//!   A face that a feature's own face lies flush with is one face with it and
//!   has the names of both: it is of what the body had there, not of the
//!   feature's kind ([`shared_kinds`], mitcad#6871).
//! - **Copies.** A body made from another (a pattern's copy) without a
//!   setting of its own prints as that one, as it takes its appearance
//!   (`made_from.rs`), on the same faces, also where a sheet feature built
//!   the sheet it is a copy of again (mitcad#7885). A linked design's body
//!   takes its source's until one is set on it here; its features stay in the
//!   source, so what they made comes along by face
//!   ([`PrintAppearance::kinds`]).
//! - A depth of 0 is no relief; it is kept only where the body would take
//!   another's relief without it.

use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use super::copied_holes::{carry_placed, carry_thread};
use super::linked_looks::{PartFace, SourceLook};
use super::{DocState, Document, ModelError, invalid, wall_under_thread};
use crate::body_history::{BodyHistory, BodySteps, Copier, WallsBefore};
use crate::copied_faces::{
    copied, copied_objects, copies_between, made_by_rounding, made_by_thread, same_face,
};
use crate::exchange::BodyKind;
use crate::features::FeatureDef;
use crate::features::cut_walls::{CutWalls, FaceFinder, OwnNames};
use crate::features::thread::PlacedThread;
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::recompute::Recomputed;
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

/// Whether each face is a plane.
fn flat_of(faces: &[crate::kernel::FaceInfo]) -> Vec<bool> {
    faces.iter().map(|face| face.surface == "plane").collect()
}

/// The names with, for a copy's faces, those of the faces they were copied
/// from: a copy that prints as the body it was made from finds that body's
/// faces so. `since` are the bodies from this one on to that body, itself left
/// out, each made from the next. A wall of a cut in a sheet (`walls`, read for
/// this body) has the cut's own name of it on that body too, by which the
/// setting keeps it: a sheet feature that built that body again before it was
/// copied, or the copy since, names the wall by the sheet's curve
/// (mitcad#7885).
fn with_originals(names: &FaceNames, walls: &OwnNames, since: &[BodyUid]) -> FaceNames {
    // (No deeper: in a sheet joined with its copy the wall under a copy's is
    // another wall of that body.)
    let on_original = |name: &FaceName| {
        let mut own = walls.own(name);
        for body in since {
            if own.feature == body.feature
                && let Some(inner) = copied(&own).cloned()
            {
                own = inner;
            }
        }
        own
    };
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
                if !walls.is_empty() {
                    all.push(on_original(name));
                }
            }
            all
        })
        .collect()
}

/// The faces patterns and mirrors put cosmetic Thread features on by their
/// places, each with the pattern or mirror (mitcad#6742).
fn placed_threads<S>(result: &Recomputed<S>) -> Vec<(FeatureUid, &PlacedThread)> {
    result
        .results
        .iter()
        .filter(|made| made.status.is_ok())
        .filter_map(|made| Some((made.uid, made.output.as_deref()?)))
        .flat_map(|(by, output)| output.placed_threads.iter().map(move |put| (by, put)))
        .collect()
}

/// The kinds of a face by what each of its names tells (`told`; `flat`: a
/// plane). Faces that lie flush are one face with the names of all
/// (mitcad#6871): where a modelled thread runs to the foot of its boss, its
/// grooves end in the plate's top, and a lip along a rim's outer edge goes on
/// from the outer walls.
///
/// - A face that is a plain one of the body too is of no kind.
/// - A flat face is a thread's only when nothing but threads made it: the
///   floor of a hole or the side of a gear that a thread ends on is the
///   hole's or the gear's.
/// - A round face stays a thread's or a machine element's whatever shares it:
///   the roots of a thread or of a gear's teeth run on into a shaft as thick,
///   and relief on them would keep the parts from fitting.
fn shared_kinds(told: &[BTreeSet<PrintSmooth>], flat: bool) -> BTreeSet<PrintSmooth> {
    let plain = told.iter().any(BTreeSet::is_empty);
    let of = |kind: PrintSmooth| match kind {
        PrintSmooth::Threads => !flat || told.iter().all(|kinds| kinds.contains(&kind)),
        PrintSmooth::MachineElements => !flat || !plain,
        PrintSmooth::Holes
        | PrintSmooth::FitsAndJoints
        | PrintSmooth::PrintBedFace
        | PrintSmooth::FilletsAndChamfers
        | PrintSmooth::Emboss => !plain,
    };
    told.iter()
        .flatten()
        .copied()
        .filter(|kind| of(*kind))
        .collect()
}

/// A face with a cosmetic thread: what put it there (the Thread feature, or a
/// pattern or mirror of it), the body it was put on and the face's name there,
/// a cut's wall in a sheet by the cut's own.
type Threaded = (FeatureUid, BodyUid, FaceName);

/// What made each face of `body`, by its `names` and the features of `state`,
/// evaluated as `result`: the kind of the feature that made it or the face it
/// is a copy of, and Threads for a face with a cosmetic thread and the copies
/// that carry it; of a face several features share, [`shared_kinds`].
/// `flat`: whether each face is a plane.
///
/// The names of cuts' walls in sheets are read for the body they are on, a
/// thread's for the one it was put on (mitcad#7886): a sheet and its copy, once
/// built again, have walls of one name, and so have two sheets that one cut
/// went through. Where no sheet tells the walls of `body` apart
/// ([`BodyHistory::told_by_sheet`]) they are read for none.
fn name_kinds<K: Kernel>(
    kernel: &K,
    state: &DocState,
    (result, body): (&Recomputed<K::Shape>, BodyUid),
    names: &FaceNames,
    flat: &[bool],
) -> Vec<BTreeSet<PrintSmooth>> {
    let def = |uid: FeatureUid| state.entry(uid).map(|entry| &entry.def);
    let steps = BodySteps::of(&state.features, &result.results);
    let history = BodyHistory {
        kernel,
        features: &state.features,
        results: &result.results,
        steps: &steps,
    };
    let here = history.own_on(body);
    let listed: FaceNames;
    let names = if here.is_empty() {
        names
    } else {
        listed = here.listed(names);
        &listed
    };
    let sheet = history.told_by_sheet(body);
    let walls_on = |on: BodyUid| {
        if sheet {
            history.own_on(on)
        } else {
            history.own().clone()
        }
    };
    // The faces cosmetic threads are on, by the thread.
    let mut threaded: Vec<Threaded> = Vec::new();
    for entry in state.features.iter().take(state.marker) {
        if let FeatureDef::Thread(thread) = &entry.def
            && !thread.modeled
            && !entry.suppressed
        {
            threaded.extend(
                thread
                    .faces
                    .iter()
                    .map(|f| (entry.uid, f.body, walls_on(f.body).meant(&f.face))),
            );
        }
    }
    // Those a pattern or mirror put a thread on (mitcad#6744).
    let placed: Vec<Threaded> = placed_threads(result)
        .into_iter()
        .map(|(by, put)| (by, put.body, walls_on(put.body).own(&put.face)))
        .collect();
    // Whether the face is one of `on` or a copy of it that `carry` tells has
    // its thread; on a sheet not one of the same cut in another body.
    let before = WallsBefore::default();
    let has_thread =
        |name: &FaceName, on: &[Threaded], carry: fn(&DocState, &[Copier], FeatureUid) -> bool| {
            on.iter().any(|(by, from, face)| {
                let copies = if same_face(name, face) {
                    Vec::new()
                } else {
                    match copies_between(name, face) {
                        Some(copies) if carry(state, &copies, *by) => copies,
                        _ => return false,
                    }
                };
                if !sheet || (copies.is_empty() && *from == body) {
                    return true;
                }
                let wall = wall_under_thread(face);
                let ways = history.ways(*by, body, &copies, &wall, &before);
                // (None where a copier kept no copy of it on this body.)
                ways.is_empty() || ways.iter().any(|way| way.body == *from)
            })
        };
    // The kind of a face that a pattern or mirror made by repeating a thread,
    // a modelled one or a cosmetic one, with the feature that made its face or
    // alone (mitcad#6746): it threads the copy of the face itself, and the
    // thread's faces there are its own
    // (`F6:thread_undercut(F6:inst1(F3:hole0.wall))`). So a fillet's and a
    // chamfer's, which it applies to the copy's edges (mitcad#6749).
    let made_there = |face: &FaceName| {
        copied_objects(def(face.feature)?)?;
        if made_by_thread(face) {
            Some(PrintSmooth::Threads)
        } else {
            made_by_rounding(face).then_some(PrintSmooth::FilletsAndChamfers)
        }
    };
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
            kinds.extend(made_there(face));
            at = copied(face);
        }
        if has_thread(name, &threaded, carry_thread) || has_thread(name, &placed, carry_placed) {
            kinds.insert(PrintSmooth::Threads);
        }
    };
    names
        .iter()
        .zip(flat)
        .map(|(names, flat)| {
            let told: Vec<BTreeSet<PrintSmooth>> = names
                .iter()
                .map(|name| {
                    let mut kinds = BTreeSet::new();
                    of(name, &mut kinds);
                    kinds
                })
                .collect();
            shared_kinds(&told, *flat)
        })
        .collect()
}

/// Which faces of `body` a setting names, and what made each face: by the
/// features of `state`, evaluated as `result`, and by what the setting knows
/// of features left behind. `flat`: whether each face is a plane. The wall of
/// a hole cut into a sheet is the cut's by either of its names
/// (mitcad#7450). `since`: the bodies from `body` on to the one the setting is
/// of, itself left out ([`with_originals`]); none when it is the body's own.
fn faces_of<K: Kernel>(
    kernel: &K,
    state: &DocState,
    (result, body): (&Recomputed<K::Shape>, BodyUid),
    setting: &PrintAppearance,
    names: &FaceNames,
    flat: &[bool],
    since: &[BodyUid],
) -> (BTreeSet<usize>, Vec<BTreeSet<PrintSmooth>>) {
    let walls = OwnNames::of(CutWalls::of(Some(&result.sheets)).on(body));
    let originals = (!since.is_empty()).then(|| with_originals(names, &walls, since));
    let find = originals.as_ref().unwrap_or(names);
    let finder = FaceFinder::new(find, &walls);
    let found = |face: &String| -> Vec<usize> {
        FaceName::from_str(face)
            .map(|name| finder.found(&name).into_iter().map(|(i, _)| i).collect())
            .unwrap_or_default()
    };
    let named = setting.faces.iter().flat_map(found).collect();
    let mut kinds = name_kinds(kernel, state, (result, body), names, flat);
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
    result: &Recomputed<K::Shape>,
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
    let listed = kernel.faces(shape).ok()?;
    let names = names_of(&listed);
    let flat = flat_of(&listed);
    let since = &chain[..at];
    let (named, kinds) = faces_of(
        kernel,
        state,
        (result, chain[0]),
        setting,
        &names,
        &flat,
        since,
    );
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
/// print appearance there. `result`: the source evaluated; `chain`: the
/// body and those it was made from; `shape`: its shape in the source, whose
/// faces are in the order the linked body's take.
pub(super) fn add_print_appearance<K: Kernel>(
    kernel: &K,
    source: &DocState,
    result: &Recomputed<K::Shape>,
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
    look.print_appearance = placed(kernel, source, result, chain, shape);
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
    /// What made each face, as far as its names say (of a modelled thread's
    /// crests they may not: `mesh_tools/thread_crests.rs`).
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

    /// The bodies from this one on to the nearest it was made from that has a
    /// print appearance, itself left out, each made from the next.
    fn since_print_appearance(&self, uid: BodyUid) -> Vec<BodyUid> {
        let mut chain = self.made_chain(uid);
        let has_one = |body: &BodyUid| {
            let attributes = self.state.body_attributes.get(body);
            attributes.is_some_and(|a| a.print_appearance.is_some())
        };
        let at = chain.iter().skip(1).position(has_one);
        chain.truncate(at.map_or(chain.len(), |at| at + 1));
        chain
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
        let flat = flat_of(&listed);
        let since = if inherited {
            self.since_print_appearance(uid)
        } else {
            Vec::new()
        };
        let (named, kinds) = faces_of(
            self.kernel(),
            &self.state,
            (&self.result, uid),
            &setting,
            &names,
            &flat,
            &since,
        );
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
                let walls = OwnNames::of(self.cut_walls_on(uid));
                let finder = FaceFinder::new(&names, &walls);
                let mut faces = BTreeSet::new();
                for face in &setting.faces {
                    let name = FaceName::from_str(face).map_err(|e| invalid(e.to_string()))?;
                    if finder.found(&name).is_empty() {
                        return Err(invalid(format!(
                            "a face picked for the print appearance is not on {}",
                            self.body_name(uid)
                        )));
                    }
                    // (A cut's wall in a sheet by the cut's own name.)
                    let kept = finder.kept_name(&name, true).filter(|kept| *kept != name);
                    faces.insert(kept.map_or_else(|| face.clone(), |kept| kept.to_string()));
                }
                setting.faces = faces;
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
        placed(
            self.kernel(),
            &self.state,
            &self.result,
            &self.made_chain(uid),
            shape,
        )
    }

    /// The print appearance of a copy of the body `uid` as a feature before
    /// the marker left it (mitcad#7681): `faces` are the copy's, which may be
    /// others than the body's now and in other places. `walls` are the cuts'
    /// own names of the walls in the sheets, read for the body (mitcad#7884);
    /// what made the faces is told as [`faces_of`] tells it ([`name_kinds`],
    /// mitcad#7886). `names` gives the copy's names of the faces
    /// the body's own setting names, `number` its name of a face by its
    /// place. What made each face comes along, as the features may stay
    /// behind. A setting taken from a body this one was made from is the
    /// copy's own, for the faces found on it.
    pub(super) fn copied_print_appearance(
        &self,
        uid: BodyUid,
        faces: &[crate::kernel::FaceInfo],
        walls: &OwnNames,
        names: &dyn Fn(&str) -> Vec<String>,
        number: &dyn Fn(u32) -> Option<String>,
    ) -> Option<PrintAppearance> {
        let (setting, inherited) = self.print_appearance(uid)?;
        let there = names_of(faces);
        let originals =
            inherited.then(|| with_originals(&there, walls, &self.since_print_appearance(uid)));
        let finder = originals
            .as_ref()
            .map(|originals| FaceFinder::new(originals, walls));
        let copies = |face: &str| -> Vec<String> {
            let Some(finder) = &finder else {
                return names(face);
            };
            let Ok(name) = FaceName::from_str(face) else {
                return Vec::new();
            };
            finder
                .found(&name)
                .into_iter()
                .filter_map(|(i, _)| number(u32::try_from(i).ok()?))
                .collect()
        };
        let mut kinds: BTreeMap<String, BTreeSet<PrintSmooth>> = BTreeMap::new();
        for (face, known) in &setting.kinds {
            for name in copies(face) {
                kinds.entry(name).or_default().extend(known);
            }
        }
        let flat = flat_of(faces);
        let made = name_kinds(
            self.kernel(),
            &self.state,
            (&self.result, uid),
            &there,
            &flat,
        );
        for (made, i) in made.into_iter().zip(0u32..) {
            if !made.is_empty()
                && let Some(name) = number(i)
            {
                kinds.entry(name).or_default().extend(made);
            }
        }
        Some(PrintAppearance {
            faces: setting.faces.iter().flat_map(|f| copies(f)).collect(),
            kinds,
            linked: false,
            ..setting.clone()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use PrintSmooth::*;

    /// The kinds of a flat and of a round face with a name for each entry,
    /// which tells these kinds.
    fn kinds(told: &[&[PrintSmooth]]) -> (Vec<PrintSmooth>, Vec<PrintSmooth>) {
        let told: Vec<BTreeSet<PrintSmooth>> = told
            .iter()
            .map(|kinds| kinds.iter().copied().collect())
            .collect();
        let of = |flat| shared_kinds(&told, flat).into_iter().collect();
        (of(true), of(false))
    }

    #[test]
    fn a_face_of_one_feature_is_of_its_kind() {
        for kind in PrintSmooth::ALL {
            assert_eq!(kinds(&[&[kind]]), (vec![kind], vec![kind]));
            assert_eq!(kinds(&[&[kind], &[kind]]), (vec![kind], vec![kind]));
        }
        assert_eq!(kinds(&[]), (vec![], vec![]));
        assert_eq!(kinds(&[&[]]), (vec![], vec![]));
        // A tapped hole's thread is of both kinds.
        let both = vec![Holes, Threads];
        assert_eq!(kinds(&[&[Holes, Threads]]), (both.clone(), both));
    }

    #[test]
    fn a_plain_face_flush_with_a_feature_s_is_of_no_kind() {
        for kind in PrintSmooth::ALL {
            // (The roots of a thread or a gear in a shaft as thick.)
            let round = match kind {
                Threads | MachineElements => vec![kind],
                _ => vec![],
            };
            assert_eq!(kinds(&[&[], &[kind]]), (vec![], round.clone()));
            assert_eq!(kinds(&[&[kind], &[], &[kind]]), (vec![], round));
        }
    }

    #[test]
    fn a_feature_s_face_that_a_thread_ends_on_stays_that_feature_s() {
        for kind in [
            Holes,
            MachineElements,
            FitsAndJoints,
            FilletsAndChamfers,
            Emboss,
        ] {
            let (flat, round) = kinds(&[&[kind], &[Threads]]);
            assert_eq!(flat, [kind]);
            assert_eq!(round.len(), 2);
        }
        // The floor of a blind tapped hole.
        assert_eq!(kinds(&[&[Holes], &[Holes, Threads]]).0, [Holes]);
        // Two features of kinds, no plain face.
        assert_eq!(kinds(&[&[Emboss], &[Holes]]).0, [Holes, Emboss]);
    }
}
