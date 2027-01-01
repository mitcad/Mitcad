// SPDX-License-Identifier: MIT
//! Data exchange: base features from imported files and from bodies an
//! importer built, export of bodies (STEP, IGES, STL, OBJ, BRep, 3MF,
//! USDZ), of the design's mechanism (URDF, `urdf`) and of a sketch's
//! geometry (DXF).
//!
//! File formats are the kernel's business ([`Kernel::read_file`],
//! [`Kernel::write_file`], which takes each body's placements, mitcad#19);
//! DXF is written by `mitcad-dxf` from the evaluated sketch, and 3MF by
//! `mitcad-3mf` and STL by the model (`stl`) from the kernel's triangle
//! meshes ([`Kernel::triangle_mesh`], mitcad#13, mitcad#17); USDZ by
//! `mitcad-usdz` from the kernel's face meshes ([`Kernel::face_meshes`],
//! `usdz`, mitcad#123). Every format has the bodies where the design shows
//! them unless the components' coordinates are asked for.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::document::{Added, BodyView, Document, InstanceView, ModelError};
use crate::features::{BaseBody, BaseDef, Brep, FeatureDef, Operation, ValueInput};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::profile::SegmentGeometry;
use crate::transform::Transform;

use mitcad_model_leaves::exchange::stl;
pub(crate) mod usdz;
/// The triangles of an STL file (binary or text), for tests (mitcad#777).
#[cfg(any(test, feature = "testing"))]
pub use stl::read as read_stl;

// The bodies on the print bed by their print bed faces (mitcad#731).
mod bed;
pub use bed::{BedChoice, BedObject, DEFAULT_PLATE, OnBed, Settle};

// The design's print plates in 3MF files (mitcad#1050).
mod plates;
pub use plates::{ExportedPlate, PlateFiles};
// The automatic orientation on the print bed (mitcad#1109).
pub use mitcad_model_leaves::exchange::orient;

// Meshes with a longest edge (mitcad#734, `MeshTolerance::max_edge`).
use mitcad_model_leaves::exchange::edges;

// STEP assemblies as components and occurrences (mitcad#1274).
mod assembly_import;
pub use assembly_import::{
    ImportStructure, ImportedComponent, ImportedFile, StepContents, file_has_assembly,
    step_contents,
};
// An import into a design with content wrapped in a component named after
// the file (mitcad#1629).
pub use assembly_import::ImportWrapper;

// STEP files of the design's component tree (mitcad#1915).
mod step_tree;
// 3D annotations in STEP AP242 files (mitcad#7236).
mod step_annotations;
pub use step_annotations::{
    AnnotationGap, AnnotationsWritten, ExportAnnotation, FileAnnotations, ImportedAnnotation,
    ImportedAnnotations,
};

// glTF files as mesh bodies and components (mitcad#1826).
mod gltf_import;
pub use gltf_import::{gltf_file_json, is_gltf_path};

// .serp files as bodies by layer, blocks as components (mitcad#1870).
mod serp_import;
pub use serp_import::is_serp_path;

// 3MF files as mesh bodies, parts placed more than once as components
// (mitcad#2156).
mod threemf_import;
pub use threemf_import::is_3mf_path;

// Animated USDZ export: time-sampled placements (mitcad#1597).
pub mod usdz_animation;
pub use usdz_animation::{
    AnimationPoses, AnimationReport, AnimationSpace, AnimationTarget, AnimationTrack, UsdzAnimation,
};

// Faces coloured on their own in STEP and IGES files as face appearances,
// and face appearances written as the faces' colours (mitcad#2313).
mod face_colors;
pub(crate) use face_colors::{color_key, imported_color_look};
// A sketch's curves in an IGES file as wire geometry (mitcad#3540).
mod sketch_iges;
// Support Regions written as a slicer's support painting (mitcad#4406).
mod support_marks;
// The bodies sent as one part: one 3MF part, one STL mesh (mitcad#5564).
mod merge;
pub use merge::MergedPart;
// The relief of the appearances' height images (mitcad#6169).
mod print_textures;
use print_textures::Textures;
pub use print_textures::{NoRelief, PrintAppearanceReport};

// The data the kernel reads and writes, below the model (mitcad#777).
pub use mitcad_model_base::exchange::{
    BodyKind, BodyPlacement, ExportBody, ExportDefinition, ExportFormat, ExportInstance,
    ExportOptions, ExportTree, FaceColor, FaceMeshes, FacedTriangleMesh, FileRead, ImportAssembly,
    ImportBody, ImportInstance, ImportPart, LengthUnit, MeshTolerance, ReadOptions, Refinement,
    RefinementPreset, StepSchema, TriangleMesh,
};

/// Where exported bodies are (mitcad#17, mitcad#19).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Coordinates {
    /// Where the design shows them: placed by their components'
    /// occurrences, a body placed twice written twice (the default).
    Design,
    /// Each body once, in its own component's coordinates.
    Component,
    /// Where the design shows them, in the frame of a coordinate system
    /// (mitcad#1775): `{"frame": "F5"}`.
    Frame(FeatureUid),
}

/// Which placements of the bodies [`Document::export_bodies`] writes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ExportPlacement {
    /// The design's coordinates when `None`.
    pub coordinates: Option<Coordinates>,
    /// Only the placements by this occurrence (a path from the root) and
    /// the occurrences in it; in the design's coordinates.
    pub within: Option<Vec<OccurrenceUid>>,
    /// 3MF and STL: the bodies on the print bed by their print bed faces
    /// (mitcad#731, `bed.rs`).
    pub on_bed: bool,
    /// Per body, the occurrences (paths from the root) whose placements
    /// are written, all of them for an empty list; a body not listed writes
    /// its placements as the design shows them. Every format in the
    /// design's coordinates (3MF since mitcad#856, the others since
    /// mitcad#4107: Export… of the occurrences picked). On the print bed
    /// in 3MF, two or more placements picked of bodies with usable print
    /// bed faces are each an object of its own (`bed.rs`).
    pub occurrences: BTreeMap<BodyUid, Vec<Vec<OccurrenceUid>>>,
    /// 3MF on the print bed (mitcad#856): occurrences sent whole, the
    /// placements in each one object, as they are assembled.
    pub whole: Vec<Vec<OccurrenceUid>>,
    /// On the print bed (mitcad#857): print bed faces chosen, each a body
    /// and the path of the placement whose face it is (empty for the design
    /// itself): the piece it is in turns onto it, whatever the rule says
    /// (`bed.rs`); one per piece.
    pub bed_faces: Vec<(BodyUid, Vec<OccurrenceUid>)>,
    /// On the print bed (mitcad#857): only how the bodies would lie, with
    /// the faces each piece kept as assembled could lie on; no file is
    /// written and nothing meshed but the faces the automatic orientation
    /// looks at (mitcad#1109; the transforms are the turns alone).
    pub plan_only: bool,
    /// On the print bed (mitcad#1109): a piece without a usable print bed
    /// face is turned onto the face the automatic orientation finds
    /// (`orient.rs`).
    pub auto_orient: bool,
    /// On the print bed (mitcad#1109): each piece's box centred over the
    /// plate and its lowest point on the bed, also without a bed face and
    /// kept as assembled (both by default).
    pub settle: Settle,
    /// 3MF on the print bed (mitcad#1050): the design's print plates
    /// instead of the bodies chosen, in one file, a file per plate or one
    /// plate (`plates.rs`).
    pub plates: Option<PlateFiles>,
    /// On the print bed (mitcad#1491): the clearance between two
    /// neighbouring pieces beyond their brims, mm; 5 mm when `None`.
    pub spacing: Option<f64>,
    /// USDZ (mitcad#1597): time-sampled placements, in the design's
    /// coordinates (`usdz_animation`); a still file when `None`.
    pub animation: Option<UsdzAnimation>,
    /// USDZ (mitcad#1596): each placement in the colours of the filaments
    /// it prints with by height, as `model_render`'s `print_colors` draws
    /// it, in place of the appearances.
    pub print_colors: bool,
    /// 3MF with a slicer's settings (mitcad#2008): the print job's material
    /// per body, a material id or None ("None (slicer's own)"); a body not
    /// listed prints with the design's. Every body None and no printer or
    /// process chosen is geometry-only delivery
    /// ([`crate::print_files::Delivery`]).
    pub print_materials: BTreeMap<BodyUid, Option<String>>,
    /// With no bodies listed (mitcad#3191): only the bodies the design
    /// shows (a placement whose body and occurrences are all shown, as the
    /// `instances` query's `visible`, and while something is isolated one
    /// the isolation shows, mitcad#4280: [`Document::shown_instances`];
    /// within `within` when given), each at its shown placements, the
    /// others left out as hidden; none shown is an error. Not with bodies
    /// listed or with print plates, which have scopes of their own.
    pub visible: bool,
    /// The visible bodies as the Display State of this name shows them
    /// (mitcad#5538, [`Document::display_state_view`]), without applying
    /// it: `visible` by the state's display and light bulbs instead of the
    /// design's own, which stay as they are. Implies `visible`; a state the
    /// design does not have is refused.
    pub display_state: Option<String>,
    /// 3MF and STL (mitcad#5564): the bodies written are one part, a 3MF
    /// file's one object of one part with one mesh, an STL file's one
    /// mesh: their solids joined as Combine's Join joins them, in the
    /// export only, the others in it as they are (`merge.rs`); on the print
    /// bed one piece. Not with print plates or occurrences sent whole.
    pub merge: bool,
    /// 3MF and STL (mitcad#6169): the bodies' print appearances as relief
    /// on their meshes (`print_textures.rs`); false writes them smooth, as
    /// every other format does.
    pub print_textures: bool,
    /// STEP AP242 (mitcad#7236): the design's annotations, laid out by
    /// the API, with the design's named views; none written when empty,
    /// and the file is then the one written before them.
    pub annotations: Vec<ExportAnnotation>,
}

/// A 3MF model before its slicer's settings (mitcad#1050,
/// [`Document::build_3mf`]): its parts and objects, each part's effective
/// settings (with a slicer's) and what was written.
pub(crate) struct Built3mf {
    pub model: mitcad_3mf::Model,
    pub settings: Vec<crate::document::EffectivePrint>,
    pub exported: Exported,
    /// Each part's placements as the design places them (in the model's
    /// order, before any turn onto the bed or move onto the plate):
    /// filament changes at planes and faces are measured with them
    /// (mitcad#1643).
    pub design: Vec<Vec<Transform>>,
    /// Each part's triangles' filaments of their faces ([`FacePrint`]),
    /// beside the mesh's triangle colours; empty for a part without any.
    pub face_prints: Vec<Vec<FacePrint>>,
}

/// What a triangle of a face coloured on its own prints in beside its core
/// colour, which is RGB.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FacePrint {
    /// The face's own filament material (mitcad#5758,
    /// [`Document::face_material_indices`]); None: the part's.
    pub material: Option<String>,
    /// The alpha its colour is kept with (mitcad#6675,
    /// [`crate::appearance::Appearance::filament_alpha`]); None: none, or
    /// the slicer's colours have none.
    pub alpha: Option<u8>,
}

/// The triangles' [`FacePrint`]s, none when no triangle has any.
fn some_prints(prints: Vec<FacePrint>) -> Vec<FacePrint> {
    if prints.iter().any(|p| *p != FacePrint::default()) {
        prints
    } else {
        Vec::new()
    }
}

/// The relief a body's mesh gets (mitcad#6169): down onto the bed in the
/// body's coordinates when the export lays it there, and where what prints
/// otherwise than set is said.
struct Relief<'a> {
    pub textures: Textures<'a>,
    pub down: Option<[f64; 3]>,
    pub warnings: &'a mut Vec<String>,
}

/// Down onto the print bed in the coordinates of a body placed by
/// `placement` and then turned by `turn`.
fn down_on_bed(turn: Option<Transform>, placement: Option<&Transform>) -> [f64; 3] {
    let placed = placement.copied().unwrap_or(Transform::IDENTITY);
    print_textures::down_through(&turn.map_or(placed, |turn| turn.after(&placed)))
}

/// A body's 3MF mesh with the colours of its faces: the mesh, the body's
/// colour and each triangle's face filament (mitcad#5758, mitcad#6675;
/// empty when no face has one).
type ColoredMesh = (mitcad_3mf::Mesh, Option<[f64; 3]>, Vec<FacePrint>);

/// The print plate a 3MF model is built on (mitcad#1050): the plate whose
/// settings its bodies take (none: each body its own plate's) and the
/// move of the placements onto the plate's place in the file, mm.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct ThreeMfPlate<'a> {
    pub plate: Option<&'a crate::print_plates::PrintPlate>,
    pub shift: [f64; 2],
}

/// What [`Document::export_bodies`] wrote.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Exported {
    /// The bodies written, in order.
    pub bodies: Vec<BodyUid>,
    /// Bodies left out and why (3MF of all bodies: sheet and empty bodies;
    /// USDZ of all bodies: hidden and empty bodies).
    pub skipped: Vec<(BodyUid, String)>,
    /// 3MF: the mesh of each written body, in `bodies` order.
    pub meshes: Vec<MeshSummary>,
    /// USDZ: the materials written (appearance ids, `color rrggbb`,
    /// `default look`).
    pub materials: Vec<String>,
    /// USDZ: what was written otherwise than the design has it (a texture
    /// whose image cannot be read); 3MF with a slicer's settings: what the
    /// slicer does not take as the design has it (mitcad#640).
    pub warnings: Vec<String>,
    /// 3MF with a slicer's settings (mitcad#4397): the warnings of
    /// `warnings` about the slicer's keys, with their keys as data.
    pub keyed_warnings: Vec<crate::print_files::KeyedWarning>,
    /// 3MF with a slicer's settings (mitcad#640): the filament slot of each
    /// written part (0 the first), in `parts` order.
    pub slots: Vec<usize>,
    /// 3MF with a slicer's settings (mitcad#1052): each written part's
    /// material (its id) and the number of its own values written, in
    /// `parts` order.
    pub printed: Vec<(String, usize)>,
    /// 3MF: the parts written, each its body and name (mitcad#1061). A
    /// body is one part, named after it; with a slicer's settings, a body
    /// whose written placements print otherwise is one part per group of
    /// placements that print alike, named after the body and the group's
    /// occurrences (`Body2 (Box:2)`).
    pub parts: Vec<(BodyUid, String)>,
    /// 3MF and STL on the print bed (mitcad#731): how the bodies were put
    /// there.
    pub on_bed: Option<OnBed>,
    /// 3MF of the print plates (mitcad#1050): each plate as written, in
    /// the design's order.
    pub plates: Vec<ExportedPlate>,
    /// USDZ with an animation (mitcad#1597): its frames and what moves.
    pub animation: Option<AnimationReport>,
    /// 3MF with a slicer's settings (mitcad#1596): the filament changes
    /// and pauses at print heights written into the project.
    pub layer_events: Vec<crate::print_files::WrittenEvent>,
    /// 3MF with a slicer's settings (mitcad#2008): geometry only or a
    /// print project.
    pub delivery: Option<crate::print_files::Delivery>,
    /// 3MF with a slicer's settings (mitcad#4348): the filament slots of
    /// each written part's faces coloured on their own (0 the first), in
    /// `parts` order; empty for a part without them or not painted.
    pub paint_slots: Vec<Vec<usize>>,
    /// 3MF and STL of the bodies as one part (mitcad#5564): what the merge
    /// joined and what went in as it is.
    pub merged: Option<MergedPart>,
    /// STEP AP242 (mitcad#7236): what became of the annotations given.
    pub annotations: AnnotationsWritten,
}

/// A body's mesh in a 3MF file: its triangles and the volume they enclose
/// (mm³), which differs from the body's by the refinement's deviation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeshSummary {
    pub triangles: usize,
    pub volume: f64,
}

/// A base feature to add from shapes (see [`Document::add_base_feature`]).
#[derive(Debug, Clone)]
pub struct BaseInput<S> {
    /// The feature's name; `Base<n>` when None.
    pub name: Option<String>,
    /// Where the bodies come from, e.g. a file name.
    pub source: Option<String>,
    pub bodies: Vec<ImportBody<S>>,
    pub operation: Operation,
    /// For join, cut and intersect; empty for all bodies.
    pub participants: Vec<BodyUid>,
    /// New bodies only: the bodies they replace, body i taking the id and
    /// name of `replaces[i]` (see [`crate::features::BaseDef::replaces`]).
    pub replaces: Vec<BodyUid>,
    /// The component it goes into (F6); the active component when None.
    pub component: Option<ComponentUid>,
    /// The control cages of the bodies that have one (an imported Form
    /// body, mitcad#1365): `cages[i]` is body i's; bodies past the end of
    /// the list have none.
    pub cages: Vec<Option<Box<crate::features::ControlCage>>>,
}

impl<S> BaseInput<S> {
    /// New bodies from the shapes.
    pub fn new(bodies: Vec<ImportBody<S>>) -> Self {
        Self {
            name: None,
            source: None,
            bodies,
            operation: Operation::NewBody,
            participants: Vec::new(),
            replaces: Vec::new(),
            component: None,
            cages: Vec::new(),
        }
    }
}

/// A body a base feature created.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportedBody {
    pub uid: BodyUid,
    pub name: String,
    pub kind: BodyKind,
}

/// The result of an import: the base feature and the bodies it created.
#[derive(Debug, Clone, PartialEq)]
pub struct Imported {
    pub feature: Added,
    pub bodies: Vec<ImportedBody>,
    /// What the import left out ([`Document::import_file`]: empty bodies).
    pub warnings: Vec<String>,
}

#[doc(hidden)]
pub fn invalid(message: impl Into<String>) -> ModelError {
    ModelError::Invalid(message.into())
}

#[doc(hidden)]
pub fn kernel_error(e: crate::kernel::KernelError) -> ModelError {
    invalid(e.to_string())
}

/// A body's export failure from the geometry kernel (mitcad#1612): the
/// body's name before the kernel's message and its detail ("Body1: a face
/// could not be triangulated …"), its places in the body, so that the
/// person reads plain words and the face is painted.
#[doc(hidden)]
pub fn body_failure(name: &str, uid: BodyUid, error: &crate::kernel::KernelError) -> String {
    crate::notice::FeatureError::from_text(&error.to_string())
        .in_body(&uid.to_string())
        .prefixed(&format!("{name}: "))
        .text()
}

/// Whether two placements of a body print alike (mitcad#1052): the same
/// material, values and slicers' own keys, wherever each comes from.
fn same_print(a: &crate::document::EffectivePrint, b: &crate::document::EffectivePrint) -> bool {
    fn plain<V, F>(map: &BTreeMap<String, (V, F)>) -> impl Iterator<Item = (&String, &V)> {
        map.iter().map(|(k, (v, _))| (k, v))
    }
    a.material == b.material
        && plain(&a.values).eq(plain(&b.values))
        && plain(&a.filament).eq(plain(&b.filament))
        && a.slicer.len() == b.slicer.len()
        && a.slicer
            .iter()
            .zip(&b.slicer)
            .all(|((da, ka), (db, kb))| da == db && plain(ka).eq(plain(kb)))
}

/// A slicer's side of a 3MF export: the slicer, the occurrence paths of a
/// body's placements (in `placements` order) and the print job's material
/// per body (mitcad#2008: a material id, or None for "None (slicer's
/// own)"; a body not listed prints with the design's).
pub(crate) type PrintSide<'a> = (
    crate::print_keys::Dialect,
    &'a dyn Fn(BodyUid) -> Vec<Option<Vec<OccurrenceUid>>>,
    &'a BTreeMap<BodyUid, Option<String>>,
);

/// An sRGB colour in [0, 1] as bytes, as the 3MF writer rounds it.
fn color_bytes(color: [f64; 3]) -> [u8; 3] {
    color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// A painted filament of a part's faces (mitcad#4348): its colour's bytes,
/// the alpha it is kept with (mitcad#6675) and the faces' own filament
/// material (mitcad#5758; None: the part's).
#[derive(Debug, Clone, PartialEq, Eq)]
struct PaintKey {
    pub bytes: [u8; 3],
    alpha: Option<u8>,
    pub material: Option<String>,
}

/// The painted filament of triangle `t` in its core colour `color`, with
/// its face's print among a part's (`prints`, by triangle; empty for none);
/// its material None when it is the part's own (`own`) or it has none
/// (mitcad#5758).
fn paint_key(prints: &[FacePrint], t: usize, color: [f64; 3], own: Option<&str>) -> PaintKey {
    let print = prints.get(t);
    PaintKey {
        bytes: color_bytes(color),
        alpha: print.and_then(|p| p.alpha),
        material: print
            .and_then(|p| p.material.clone())
            .filter(|m| Some(m.as_str()) != own),
    }
}

/// The unit of a 3MF file's model.
fn three_mf(unit: LengthUnit) -> mitcad_3mf::Unit {
    match unit {
        LengthUnit::Millimeter => mitcad_3mf::Unit::Millimeter,
        LengthUnit::Centimeter => mitcad_3mf::Unit::Centimeter,
        LengthUnit::Meter => mitcad_3mf::Unit::Meter,
        LengthUnit::Inch => mitcad_3mf::Unit::Inch,
        LengthUnit::Foot => mitcad_3mf::Unit::Foot,
    }
}

/// Refuses a file unit that is not a positive length.
pub(crate) fn check_unit(options: &ReadOptions) -> Result<(), ModelError> {
    if options.unit_mm > 0.0 && options.unit_mm.is_finite() {
        Ok(())
    } else {
        Err(invalid(format!(
            "the file unit must be greater than zero, got {} mm",
            options.unit_mm
        )))
    }
}

/// The file name without directories, for the `source` of a base feature.
pub(crate) fn file_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(path)
        .to_owned()
}

/// `name`, or `name (2)`, `name (3)`, ... the first one not taken.
#[doc(hidden)]
pub fn unique_name(name: &str, taken: &mut BTreeSet<String>) -> String {
    let name = name.trim();
    let unique = std::iter::once(name.to_owned())
        .chain((2..).map(|n| format!("{name} ({n})")))
        .find(|n| !taken.contains(n))
        .expect("an unused name exists");
    taken.insert(unique.clone());
    unique
}

impl<K: Kernel> Document<K> {
    /// Shapes as the bodies of a base feature: B-rep data with their names
    /// and colours.
    #[doc(hidden)]
    pub fn base_bodies(
        &self,
        bodies: &[ImportBody<K::Shape>],
    ) -> Result<Vec<BaseBody>, ModelError> {
        let mut out = Vec::with_capacity(bodies.len());
        for (i, body) in bodies.iter().enumerate() {
            let fail = |e: crate::kernel::KernelError| invalid(format!("body {i}: {e}"));
            let kind = self.kernel().body_kind(&body.shape).map_err(fail)?;
            if kind == BodyKind::Empty {
                return Err(invalid(format!("body {i} is empty")));
            }
            let data = self.kernel().brep_data(&body.shape).map_err(fail)?;
            out.push(BaseBody {
                name: body.name.clone().filter(|n| !n.trim().is_empty()),
                color: body.color,
                mesh: kind == BodyKind::Mesh,
                brep: Brep::new(data),
                number: None,
                first_face: None,
                cage: None,
                material: None,
                appearance: None,
                face_appearances: BTreeMap::new(),
                grain: None,
                face_materials: BTreeMap::new(),
                source: None,
                reference: false,
                wing: None,
            });
        }
        Ok(out)
    }

    /// Adds a base feature holding the shapes as bodies, at the marker:
    /// new bodies named after the shapes (unnamed ones get `Body<n>`), or a
    /// join, cut or intersect with participant bodies. This is how an
    /// importer adds bodies it built itself, such as the .f3d importer's
    /// bodies without history and its fallback for features it cannot
    /// replay. The shapes are stored as B-rep data in the feature.
    pub fn add_base_feature(&mut self, base: BaseInput<K::Shape>) -> Result<Imported, ModelError> {
        let label = match &base.name {
            Some(name) => format!("Add {name}"),
            None => "Add Base Feature".to_owned(),
        };
        let mut imported = self.add_base_features(&label, vec![base])?;
        Ok(imported.remove(0))
    }

    /// Adds several base features as one undo step named `label`.
    pub fn add_base_features(
        &mut self,
        label: &str,
        features: Vec<BaseInput<K::Shape>>,
    ) -> Result<Vec<Imported>, ModelError> {
        self.add_base_features_with(label, features, false)
    }

    /// [`Document::add_base_features`] with each new body's colour and its
    /// faces' colours (`face_colors`) as their appearances, as the STEP
    /// import gives them (mitcad#2423): for importers outside the model
    /// that read colours (the `.sldprt` import, mitcad#2929).
    pub fn add_colored_base_features(
        &mut self,
        label: &str,
        features: Vec<BaseInput<K::Shape>>,
    ) -> Result<Vec<Imported>, ModelError> {
        self.add_base_features_with(label, features, true)
    }

    /// [`Document::add_base_features`]; with `color_looks` (a STEP, IGES,
    /// BRep, STL or OBJ import, mitcad#2423) each new body with a colour
    /// gets the appearance of its colour (`face_colors`), set in the same
    /// change that adds the features, so that the import's recompute stays
    /// its last.
    pub(crate) fn add_base_features_with(
        &mut self,
        label: &str,
        features: Vec<BaseInput<K::Shape>>,
        color_looks: bool,
    ) -> Result<Vec<Imported>, ModelError> {
        if features.is_empty() {
            return Err(invalid("nothing to import"));
        }
        let mut defs = Vec::with_capacity(features.len());
        // Each body's data with the shape it was written from: the
        // evaluation adopts the shape rather than reading the data back
        // (mitcad#244).
        let mut written_from = Vec::new();
        for base in &features {
            let component = base.component.unwrap_or(self.active_component());
            self.state().editable(component)?;
            let mut bodies = self.base_bodies(&base.bodies)?;
            // The bodies' control cages (mitcad#1365).
            for (body, cage) in bodies.iter_mut().zip(&base.cages) {
                body.cage.clone_from(cage);
            }
            for (body, input) in bodies.iter().zip(&base.bodies) {
                written_from.push((body.brep.clone(), input.shape.clone()));
            }
            let def = FeatureDef::<ValueInput>::Base(BaseDef {
                operation: base.operation,
                participants: base.participants.clone(),
                source: base.source.clone(),
                replaces: base.replaces.clone(),
                ..BaseDef::new(bodies)
            });
            defs.push((def, base.name.clone(), component));
        }
        let mut taken: BTreeSet<String> = self.bodies().into_iter().map(|b| b.name).collect();
        let depth = self.undo_depth();
        // The bodies' colours as their appearances (mitcad#2423): made
        // before the features, set with them.
        let (looks, mut look_warnings) = if color_looks {
            self.body_color_looks(&features)
        } else {
            (
                vec![Vec::new(); features.len()],
                vec![Vec::new(); features.len()],
            )
        };
        let looks_made = self.undo_depth() > depth;
        let added = self.with_written_from(written_from, |doc| {
            doc.apply(|state| {
                taken.extend(state.body_names.values().cloned());
                let mut added = Vec::with_capacity(defs.len());
                for ((def, name, component), looks) in defs.iter().zip(&looks) {
                    let feature = state.add_feature_in(def, name.as_deref(), *component)?;
                    if let FeatureDef::Base(base) = def
                        && base.operation == Operation::NewBody
                    {
                        // Bodies that replace others keep those bodies' names.
                        let replacing = base.replaces.len();
                        for (i, body) in (0..).zip(&base.bodies).skip(replacing) {
                            if let Some(name) = &body.name {
                                let name = unique_name(name, &mut taken);
                                state.body_names.insert(BodyUid::new(feature.uid, i), name);
                            }
                        }
                    }
                    if let FeatureDef::Base(base) = def {
                        for (i, look) in (0..).zip(looks) {
                            if let Some(id) = look {
                                let attributes = state
                                    .body_attributes
                                    .entry(base.body_uid(feature.uid, i))
                                    .or_default();
                                attributes.appearance = Some(id.clone());
                            }
                        }
                    }
                    added.push(feature);
                }
                Ok((label.to_owned(), added))
            })
        })?;
        // Faces coloured on their own in the file (mitcad#2313): face
        // appearances, in the same undo step.
        let mut coloured = Vec::with_capacity(added.len());
        for ((feature, (def, _, _)), base) in added.iter().zip(&defs).zip(&features) {
            let mut inputs = Vec::new();
            if let FeatureDef::Base(def) = def
                && matches!(def.operation, Operation::NewBody | Operation::NewComponent)
            {
                inputs.extend(
                    (0..)
                        .zip(&base.bodies)
                        .filter(|(_, body)| !body.face_colors.is_empty())
                        .map(|(i, body)| face_colors::FaceInput {
                            body: def.body_uid(feature.uid, i),
                            color: body.color,
                            faces: body.face_colors.clone(),
                        }),
                );
            }
            coloured.push(inputs);
        }
        let any_painted = coloured.iter().any(|inputs| !inputs.is_empty());
        let mut painted = if any_painted {
            self.paint_imported_faces(&coloured)
        } else {
            vec![Vec::new(); added.len()]
        };
        if any_painted || looks_made {
            self.merge_undo(depth, label);
        }
        // What the bodies' colours could not do (mitcad#2423) first.
        for (warnings, mut looks) in painted.iter_mut().zip(look_warnings.drain(..)) {
            looks.append(warnings);
            *warnings = looks;
        }
        let all = self.bodies();
        let mut result = Vec::with_capacity(added.len());
        // (By feature: an assembly has thousands of both, mitcad#8130.)
        let mut by_feature: BTreeMap<FeatureUid, Vec<usize>> = BTreeMap::new();
        for (i, body) in all.iter().enumerate() {
            by_feature.entry(body.uid.feature).or_default().push(i);
        }
        for ((feature, base), warnings) in added.into_iter().zip(&features).zip(painted) {
            let mut bodies = Vec::new();
            let mut mine = by_feature.remove(&feature.uid).unwrap_or_default();
            if !base.replaces.is_empty() {
                mine.extend((0..all.len()).filter(|i| base.replaces.contains(&all[*i].uid)));
                mine.sort_unstable();
                mine.dedup();
            }
            for body in mine.into_iter().map(|i| &all[i]) {
                bodies.push(ImportedBody {
                    uid: body.uid,
                    name: body.name.clone(),
                    kind: self.kernel().body_kind(body.shape).map_err(kernel_error)?,
                });
            }
            result.push(Imported {
                feature,
                bodies,
                warnings,
            });
        }
        Ok(result)
    }

    /// Imports a STEP, IGES, BRep, STL or OBJ file as a base feature: one
    /// body per part or solid (STEP, IGES, BRep) or object (OBJ), a mesh
    /// body for STL. Empty bodies (a part without geometry) are left out
    /// with a warning; a file of only empty bodies is refused.
    pub fn import_file(
        &mut self,
        path: &str,
        options: &ReadOptions,
        name: Option<&str>,
    ) -> Result<Imported, ModelError> {
        check_unit(options)?;
        let bodies = self.read_stoppable(|kernel| kernel.read_file(path, options))?;
        self.import_read_bodies(path, bodies, name, false)
            .map(|(imported, _)| imported)
    }

    /// Runs `read`, a file's read by the kernel, so that the document's
    /// monitor stops it inside (mitcad#2032): the memory guard of model
    /// commands, or the user's cancel, stops a STEP or IGES transfer
    /// ([`Kernel::interruptible`]; the parsing before it cannot be
    /// stopped). A read cancelled before it starts, while it runs or just
    /// after it ends fails with the monitor's reason (the guard's refusal
    /// of an import), else as cancelled; nothing of the file is in the
    /// design yet, so it is as it was before the command.
    #[doc(hidden)]
    pub fn read_stoppable<T>(
        &self,
        read: impl FnOnce(&K) -> Result<T, crate::kernel::KernelError>,
    ) -> Result<T, ModelError> {
        let Some(monitor) = self.monitor().cloned() else {
            return read(self.kernel()).map_err(kernel_error);
        };
        let stopped = |monitor: &crate::RecomputeMonitor| {
            monitor
                .cancel_reason()
                .map_or(ModelError::Cancelled, ModelError::Invalid)
        };
        if monitor.is_cancelled() {
            return Err(stopped(&monitor));
        }
        let kernel = self.kernel();
        let result = kernel.interruptible(&monitor, || read(kernel));
        if monitor.is_cancelled() {
            return Err(stopped(&monitor));
        }
        result.map_err(kernel_error)
    }

    /// Fails when the document's monitor was cancelled, with its reason
    /// (mitcad#5116): a mesh file's export checks it before each body it
    /// meshes. The memory guard of model commands cancels the monitor
    /// before the process runs out of memory, and an export that meshed on
    /// regardless (thousands of bodies, each held until the file is
    /// written) went on until an allocation failed and ended the process
    /// without a word. Nothing is written then: the file comes after the
    /// meshes.
    pub(crate) fn export_stopped(&self) -> Result<(), ModelError> {
        match self.monitor() {
            Some(monitor) if monitor.is_cancelled() => Err(monitor
                .cancel_reason()
                .map_or(ModelError::Cancelled, ModelError::Invalid)),
            _ => Ok(()),
        }
    }

    /// The bodies read from the file at `path` as one base feature
    /// ([`Document::import_file`]); with `wrap` in a new component named
    /// after the file, placed in the active component (mitcad#1629). One
    /// undo step; nothing stays of a failed import.
    pub(crate) fn import_read_bodies(
        &mut self,
        path: &str,
        bodies: Vec<ImportBody<K::Shape>>,
        name: Option<&str>,
        wrap: bool,
    ) -> Result<(Imported, Option<ImportWrapper>), ModelError> {
        if bodies.is_empty() {
            return Err(invalid(format!("{path} has no bodies")));
        }
        // Here, unlike in base_bodies, an empty body is no error: nothing
        // refers to the file's bodies by index yet.
        let count = bodies.len();
        let mut kept = Vec::with_capacity(count);
        let mut warnings = Vec::new();
        for (i, body) in bodies.into_iter().enumerate() {
            let kind = self
                .kernel()
                .body_kind(&body.shape)
                .map_err(|e| invalid(format!("body {i}: {e}")))?;
            if kind == BodyKind::Empty {
                let named = match body.name.as_deref().map(str::trim) {
                    Some(name) if !name.is_empty() => format!("body {i} ({name})"),
                    _ => format!("body {i}"),
                };
                warnings.push(format!("{named} is empty: left out"));
            } else {
                kept.push(body);
            }
        }
        if kept.is_empty() {
            return Err(invalid(format!(
                "{path} has only empty bodies ({count}): nothing to import"
            )));
        }
        let source = file_name(path);
        let label = format!("Import {source}");
        let depth = self.undo_depth();
        let (mut imported, wrapper) = self.taken_back_if_failed(|doc| {
            let wrapper = if wrap {
                Some(doc.add_import_wrapper(path)?)
            } else {
                None
            };
            let base = BaseInput {
                name: name.map(str::to_owned),
                source: Some(source),
                component: wrapper.as_ref().map(|w| w.component),
                ..BaseInput::new(kept)
            };
            // The bodies' colours as their appearances (mitcad#2423).
            let mut added = doc.in_one_undo_step(&label, |doc| {
                doc.add_base_features_with(&label, vec![base], true)
            })?;
            if wrapper.is_some() {
                doc.merge_undo(depth, &label);
            }
            Ok::<_, ModelError>((added.remove(0), wrapper))
        })?;
        // The empty bodies left out, then what the bodies' and the faces'
        // colours could not do (mitcad#2423, mitcad#2313).
        warnings.append(&mut imported.warnings);
        imported.warnings = warnings;
        Ok((imported, wrapper))
    }

    /// Writes bodies at the marker to a file; all bodies when `bodies` is
    /// empty (the visible ones with `placement.visible`). Bodies keep their display names, and `colors` or else the
    /// colours of imported bodies; in STEP, IGES and OBJ files `colors` or
    /// else their looks ([`Document::export_look_color`], mitcad#3677). Mesh bodies go only to STL, OBJ, BRep,
    /// 3MF and USDZ files. Every format has the bodies where the design
    /// shows them (mitcad#17, mitcad#19), unless `placement` asks for the components'
    /// coordinates; with an occurrence, only its placements (all bodies:
    /// those it places). A 3MF file holds the solids and meshes (of all
    /// bodies, sheet and empty bodies are left out) as the parts of one
    /// object, each placed where its component's occurrences place it; a
    /// STEP file keeps the components that place the bodies as its
    /// assemblies, each written once (mitcad#1915, `step_tree`); a USDZ file
    /// keeps the occurrences as a hierarchy and the bodies' appearances (of
    /// all bodies, hidden ones are left out; `usdz`).
    pub fn export_bodies(
        &self,
        path: &str,
        bodies: &[BodyUid],
        options: &ExportOptions,
        colors: &BTreeMap<BodyUid, [f64; 3]>,
        placement: &ExportPlacement,
    ) -> Result<Exported, ModelError> {
        let format = options.format;
        // A URDF package has its own writer (mitcad#2100).
        if format == ExportFormat::Urdf {
            return Err(invalid(
                "a URDF package is written from the whole design (export_urdf)",
            ));
        }
        // Print colours by height (mitcad#1596): a USDZ file's.
        if placement.print_colors && format != ExportFormat::Usdz {
            return Err(invalid(
                "print colors by height are written into USDZ files (and drawn by model_render)",
            ));
        }
        // An animation (mitcad#1597): USDZ only, where the design places
        // the bodies.
        if placement.animation.is_some() {
            if format != ExportFormat::Usdz {
                return Err(invalid(
                    "an animation is written only to USDZ files (format usdz)",
                ));
            }
            if placement.coordinates == Some(Coordinates::Component) {
                return Err(invalid(
                    "an animation moves the bodies where the design places them: leave out \
                     coordinates component",
                ));
            }
        }
        // A coordinate system's frame (mitcad#1775): the design's
        // placements taken into it, for the formats that write placements
        // or placed meshes.
        let frame = match placement.coordinates {
            Some(Coordinates::Frame(uid)) => {
                if placement.on_bed || placement.plates.is_some() || placement.plan_only {
                    return Err(invalid(
                        "bodies are put on the print bed from the design's coordinates, not in a \
                         coordinate system",
                    ));
                }
                if format == ExportFormat::Usdz {
                    return Err(invalid(
                        "a USDZ file keeps the design's coordinates: a coordinate system is for \
                         STEP, IGES, BRep, OBJ, STL and 3MF files",
                    ));
                }
                Some(self.export_frame(uid)?)
            }
            _ => None,
        };
        // The visible bodies (mitcad#3191): the scope of the bodies left
        // out, not of a list or of the print plates. By a Display State
        // (mitcad#5538): as the state shows them.
        let by_state = match placement.display_state.as_deref() {
            Some(name) => Some(self.display_state_view(name)?),
            None => None,
        };
        let visible = placement.visible || by_state.is_some();
        if visible && !bodies.is_empty() {
            return Err(invalid(
                "the visible bodies are written when no bodies are listed: give the bodies or \
                 visible, not both",
            ));
        }
        if visible && placement.plates.is_some() {
            return Err(invalid(
                "the print plates write the bodies they hold: leave out visible",
            ));
        }
        // The design's print plates (mitcad#1050, `plates.rs`), which keep
        // their own pieces: not as one part (mitcad#5564).
        if placement.merge && placement.plates.is_some() {
            return Err(invalid(
                "the print plates keep their own pieces: leave out the bodies as one part",
            ));
        }
        if let Some(files) = placement.plates {
            return self.export_plates(path, bodies, options, colors, placement, files);
        }
        let design = placement.coordinates != Some(Coordinates::Component);
        let within = placement.within.as_deref();
        if within.is_some() && !design {
            return Err(invalid(
                "the placements of an occurrence are in the design's coordinates",
            ));
        }
        if placement.on_bed {
            if !matches!(
                format,
                ExportFormat::ThreeMf | ExportFormat::Stl | ExportFormat::Obj
            ) {
                return Err(invalid(
                    "only 3MF, STL and OBJ files put the bodies on the print bed",
                ));
            }
            if !design {
                return Err(invalid(
                    "bodies are put on the print bed from the design's coordinates",
                ));
            }
        } else if !placement.bed_faces.is_empty() || placement.plan_only {
            // mitcad#857.
            return Err(invalid(
                "a print bed face chosen, and the plan, are for the bodies put on the print bed (on_bed)",
            ));
        }
        // The occurrences picked (mitcad#856; every format since
        // mitcad#4107), the occurrences sent whole (3MF, mitcad#856).
        if !placement.whole.is_empty() && format != ExportFormat::ThreeMf {
            return Err(invalid("only 3MF files take the occurrences sent whole"));
        }
        if (!placement.occurrences.is_empty() || !placement.whole.is_empty()) && !design {
            return Err(invalid(
                "the occurrences to write are in the design's coordinates",
            ));
        }
        if placement.whole.iter().any(Vec::is_empty) {
            return Err(invalid(
                "an occurrence sent whole is an occurrence, not the design",
            ));
        }
        // The bodies as one part (mitcad#5564): 3MF and STL, one piece.
        if placement.merge {
            if !matches!(format, ExportFormat::ThreeMf | ExportFormat::Stl) {
                return Err(invalid(
                    "only 3MF and STL files take the bodies as one part",
                ));
            }
            if !placement.whole.is_empty() {
                return Err(invalid(
                    "the bodies as one part are one piece: leave out the occurrences sent whole",
                ));
            }
            if !design {
                return Err(invalid(
                    "the bodies as one part are joined where the design places them",
                ));
            }
        }
        let all = self.bodies();
        let mut chosen: Vec<_> = if bodies.is_empty() {
            // Without the wings that are only references (mitcad#7196) and
            // what a Remove Component step took out (mitcad#8216).
            let removed = self.removed_bodies();
            all.iter()
                .filter(|b| !removed.contains(&b.uid) && !self.is_reference_body(b.uid))
                .collect()
        } else {
            let mut chosen = Vec::new();
            for (i, uid) in bodies.iter().enumerate() {
                if bodies[..i].contains(uid) {
                    return Err(invalid(format!("body {uid} is listed more than once")));
                }
                chosen.push(all.iter().find(|b| b.uid == *uid).ok_or_else(|| {
                    invalid(format!("body {uid} does not exist at the timeline marker"))
                })?);
            }
            chosen
        };
        // Where the design shows the bodies: the instances of their
        // components (within the occurrence).
        // A Display State's (mitcad#5538): every placement with `visible`
        // as the state puts it, and its isolation.
        let (state_instances, state_isolation) = by_state.unzip();
        let all_instances = || state_instances.clone().unwrap_or_else(|| self.instances());
        let instances = if design { all_instances() } else { Vec::new() };
        let inside = |i: &InstanceView| within.is_none_or(|w| i.path.starts_with(w));
        let placed = |body: BodyUid| instances.iter().any(|i| i.body == body && inside(i));
        // Only the bodies the design shows (mitcad#3191): a body with a
        // shown placement (in the occurrence, when given), visible and,
        // while something is isolated, in the isolation (mitcad#4280); in
        // components' coordinates too, where the placements are not written.
        let isolation = match state_isolation {
            Some(isolation) => isolation,
            None if visible => self.isolation(),
            None => Vec::new(),
        };
        let shows = |i: &InstanceView| crate::document::instance_shown(&isolation, i);
        if visible {
            let listed = if design { None } else { Some(all_instances()) };
            let views = listed.as_deref().unwrap_or(instances.as_slice());
            chosen.retain(|b| {
                views
                    .iter()
                    .any(|i| i.body == b.uid && shows(i) && inside(i))
            });
            if chosen.is_empty() {
                return Err(invalid("there are no visible bodies to export"));
            }
        }
        if let Some(occurrence) = within {
            if bodies.is_empty() {
                chosen.retain(|b| placed(b.uid));
            } else if let Some(body) = chosen.iter().find(|b| !placed(b.uid)) {
                return Err(invalid(format!(
                    "{} is not placed in {}",
                    body.name,
                    self.assembly().path_name(occurrence)
                )));
            }
        }
        // A body of curves only (a Reference Geometry of edges, mitcad#3360)
        // goes to the formats that hold curves: listed for another format
        // it is refused in words; of the whole design it is left out.
        if !matches!(
            format,
            ExportFormat::Step | ExportFormat::Iges | ExportFormat::Brep
        ) {
            if !bodies.is_empty()
                && let Some(body) = chosen.iter().find(|b| self.curves_only(b.shape))
            {
                return Err(invalid(format!(
                    "{} holds only curves, which {} files cannot hold: export it to STEP, IGES \
                     or BRep",
                    body.name,
                    format.as_str().to_uppercase()
                )));
            }
            chosen.retain(|b| !self.curves_only(b.shape));
        }
        if chosen.is_empty() {
            return Err(invalid("there are no bodies to export"));
        }
        // Each body's occurrences picked place it (mitcad#856).
        for (body, paths) in &placement.occurrences {
            let Some(view) = chosen.iter().find(|b| b.uid == *body) else {
                return Err(invalid(format!(
                    "{} is not among the bodies written",
                    self.body_name(*body)
                )));
            };
            for path in paths {
                if !instances
                    .iter()
                    .any(|i| i.body == *body && i.path == *path && inside(i))
                {
                    let name = self.assembly().path_name(path);
                    return Err(invalid(if name.is_empty() {
                        format!("{} is not placed by the design itself", view.name)
                    } else {
                        format!("{} is not placed by {name}", view.name)
                    }));
                }
            }
        }
        let tolerance = options.refinement.tolerance();
        if !(tolerance.deviation > 0.0 && tolerance.angle > 0.0) {
            return Err(invalid(
                "the mesh deviation and angle must be greater than zero",
            ));
        }
        if !(tolerance.max_edge >= 0.0 && tolerance.max_edge.is_finite()) {
            return Err(invalid(
                "the maximum edge length must be greater than zero (or 0 for none)",
            ));
        }
        let color = |uid: BodyUid| {
            colors
                .get(&uid)
                .copied()
                .or_else(|| self.imported_color(uid))
        };
        // STEP, IGES and OBJ files (mitcad#3677): every body in a colour,
        // the command's, else its look as the view shows it
        // ([`Document::export_look_color`]); the other formats as `color`.
        let look_color = |uid: BodyUid| {
            if matches!(
                format,
                ExportFormat::Step | ExportFormat::Iges | ExportFormat::Obj
            ) {
                Some(
                    colors
                        .get(&uid)
                        .copied()
                        .unwrap_or_else(|| self.export_look_color(uid)),
                )
            } else {
                color(uid)
            }
        };
        // A body's placements: by the occurrences picked (mitcad#856), else
        // by the shown occurrences of its component, by all of them when
        // none is shown; once in component coordinates. Of the visible
        // bodies, only the placements the isolation shows (mitcad#4280).
        let instances_of = |body: BodyUid| {
            let mine: Vec<&InstanceView> = instances
                .iter()
                .filter(|i| i.body == body && inside(i))
                .collect();
            let picked = placement.occurrences.get(&body).filter(|p| !p.is_empty());
            let shown: Vec<&InstanceView> = mine
                .iter()
                .copied()
                .filter(|i| picked.map_or(shows(i), |paths| paths.contains(&i.path)))
                .collect();
            if shown.is_empty() && picked.is_none() {
                mine
            } else {
                shown
            }
        };
        // A placement that is no number is refused as a mesh's point is
        // (mitcad#7906).
        if matches!(format, ExportFormat::ThreeMf | ExportFormat::Stl)
            && let Some(body) = instances
                .iter()
                .filter(|i| !i.transform.is_finite() && shows(i) && inside(i))
                .find_map(|i| chosen.iter().find(|b| b.uid == i.body))
        {
            return Err(invalid(format!(
                "{} cannot be written: its component is placed nowhere; hide the component to \
                 export the others",
                body.name
            )));
        }
        // In a coordinate system's frame (mitcad#1775), each placement
        // taken on into it.
        let into_frame = |t: Transform| frame.map_or(t, |f| f.after(&t));
        let placed_at = |body: BodyUid| {
            let mut out: Vec<BodyPlacement> = instances_of(body)
                .iter()
                .map(|i| BodyPlacement {
                    transform: into_frame(i.transform),
                    name: i.path_name.clone(),
                })
                .collect();
            if out.is_empty() {
                out.push(BodyPlacement {
                    transform: into_frame(Transform::IDENTITY),
                    name: String::new(),
                });
            }
            out
        };
        let placements = |body: BodyUid| -> Vec<Transform> {
            placed_at(body).into_iter().map(|p| p.transform).collect()
        };
        // The occurrence paths of the placements, None for a body not
        // placed (mitcad#856).
        let paths = |body: BodyUid| -> Vec<Option<Vec<OccurrenceUid>>> {
            let found: Vec<Option<Vec<OccurrenceUid>>> = instances_of(body)
                .iter()
                .map(|i| Some(i.path.clone()))
                .collect();
            if found.is_empty() { vec![None] } else { found }
        };
        // The print bed faces chosen (mitcad#857): of a body written, with
        // a face that can lie on the bed, at a placement written.
        for (body, path) in &placement.bed_faces {
            let Some(view) = chosen.iter().find(|b| b.uid == *body) else {
                return Err(invalid(format!(
                    "{} is not among the bodies written",
                    self.body_name(*body)
                )));
            };
            // Its print orientation: a face, or a direction (mitcad#2910).
            match self.print_bed_down(*body) {
                None => {
                    return Err(invalid(format!("{} has no print bed face", view.name)));
                }
                // Gone, not planar, or of a body that is not printed.
                Some(Err(why)) => return Err(invalid(format!("{}: {why}", view.name))),
                Some(Ok(_)) => {}
            }
            if !paths(*body)
                .iter()
                .any(|p| p.as_deref().unwrap_or(&[]) == path.as_slice())
            {
                let name = self.assembly().path_name(path);
                return Err(invalid(if name.is_empty() {
                    format!(
                        "{} is not written as the design itself places it",
                        view.name
                    )
                } else {
                    format!("{} is not written where {name} places it", view.name)
                }));
            }
        }
        // On the print bed (mitcad#731): the bodies' bed faces, and the turn
        // that takes the one face down (or the automatic orientation's,
        // mitcad#1109); for 3MF, each object's (below).
        let rules = bed::BedRules {
            chosen: &placement.bed_faces,
            auto_orient: placement.auto_orient,
            settle: placement.settle,
            spacing: placement.spacing.unwrap_or(bed::GAP),
        };
        let mut on_bed = if placement.on_bed && format != ExportFormat::ThreeMf {
            let uids: Vec<BodyUid> = chosen.iter().map(|b| b.uid).collect();
            Some(self.bed_plan(&uids, &placements, &paths, &rules)?)
        } else {
            None
        };
        // Only the plan (mitcad#857).
        if placement.plan_only && format != ExportFormat::ThreeMf {
            let mut exported = Exported {
                bodies: chosen.iter().map(|b| b.uid).collect(),
                ..Exported::default()
            };
            self.report_bed(&mut exported, on_bed);
            return Ok(exported);
        }
        // The print appearances' relief (mitcad#6169).
        let textures = placement.print_textures.then_some(Textures {
            folder: options.design_folder.as_deref(),
        });
        if format == ExportFormat::ThreeMf {
            // On the print bed as objects (mitcad#856), a face chosen
            // turning the one it is in (mitcad#857).
            // The bodies as one part are one piece (mitcad#5564).
            let none = BTreeMap::new();
            let (picked, whole) = if placement.merge {
                (&none, &[][..])
            } else {
                (&placement.occurrences, placement.whole.as_slice())
            };
            let mut pieces = if placement.on_bed {
                let uids: Vec<BodyUid> = chosen.iter().map(|b| b.uid).collect();
                Some(self.bed_pieces(&uids, &placements, &paths, picked, whole, &rules)?)
            } else {
                None
            };
            // Only the plan (mitcad#857): the pieces' turns, unwritten.
            if placement.plan_only {
                let mut exported = Exported {
                    bodies: chosen.iter().map(|b| b.uid).collect(),
                    ..Exported::default()
                };
                let merged = pieces.map(|p| self.merged_bed(p, placement.settle));
                self.report_bed(&mut exported, merged);
                return Ok(exported);
            }
            let mut exported = self.export_3mf(
                path,
                &chosen,
                bodies.is_empty(),
                &tolerance,
                options.unit,
                color,
                placements,
                options.dialect.map(|d| {
                    (
                        d,
                        &paths as &dyn Fn(BodyUid) -> Vec<Option<Vec<OccurrenceUid>>>,
                        &placement.print_materials,
                    )
                }),
                pieces.as_mut(),
                placement.settle.center,
                placement.merge,
                textures,
            )?;
            if let Some(pieces) = pieces {
                on_bed = Some(self.merged_bed(pieces, placement.settle));
            }
            self.report_bed(&mut exported, on_bed);
            return Ok(exported);
        }
        if format == ExportFormat::Stl {
            let mut exported = self.export_stl(
                path,
                &chosen,
                &tolerance,
                options,
                placements,
                on_bed.as_mut(),
                placement.merge,
                textures,
            )?;
            self.report_bed(&mut exported, on_bed);
            return Ok(exported);
        }
        if format == ExportFormat::Obj && (on_bed.is_some() || tolerance.max_edge > 0.0) {
            // The model's meshes (mitcad#734): split to the longest edge,
            // and placed on the print bed; the kernel writes them.
            let placed: Vec<Vec<BodyPlacement>> = chosen
                .iter()
                .map(|b| if design { placed_at(b.uid) } else { Vec::new() })
                .collect();
            let mut exported = self.export_obj_meshes(
                path,
                &chosen,
                &placed,
                &tolerance,
                options,
                look_color,
                on_bed.as_mut(),
            )?;
            self.report_bed(&mut exported, on_bed);
            return Ok(exported);
        }
        if format == ExportFormat::Usdz {
            // The placements with their occurrence paths (mitcad#123): of a
            // body with occurrences picked, those alone (mitcad#4107).
            let inside: Vec<InstanceView> = instances
                .iter()
                .filter(|i| {
                    inside(i)
                        && placement
                            .occurrences
                            .get(&i.body)
                            .filter(|p| !p.is_empty())
                            .is_none_or(|paths| paths.contains(&i.path))
                })
                .cloned()
                .collect();
            return self.export_usdz(
                path,
                &chosen,
                bodies.is_empty(),
                &tolerance,
                color,
                design.then_some(inside.as_slice()),
                within.map_or(0, <[OccurrenceUid]>::len),
                options.design_folder.as_deref(),
                placement.animation.as_ref(),
                placement.print_colors,
            );
        }
        // The kernel's formats (mitcad#19): each body with its placements in
        // the design's coordinates, without any in the components'.
        let placed: Vec<Vec<BodyPlacement>> = chosen
            .iter()
            .map(|b| if design { placed_at(b.uid) } else { Vec::new() })
            .collect();
        // STEP and IGES write the faces' appearances as their colours
        // (mitcad#2313), OBJ as the faces' materials (mitcad#3837: Print
        // Regions' colours).
        let face_colors: Vec<Vec<FaceColor>> = chosen
            .iter()
            .map(|b| {
                if matches!(
                    format,
                    ExportFormat::Step | ExportFormat::Iges | ExportFormat::Obj
                ) {
                    self.face_colors(b.uid)
                } else {
                    Vec::new()
                }
            })
            .collect();
        let mut out = Vec::with_capacity(chosen.len());
        for ((body, placements), face_colors) in chosen.iter().zip(&placed).zip(&face_colors) {
            // Stopped by the monitor between bodies, before the kernel
            // writes the file (mitcad#5116).
            self.export_stopped()?;
            let kind = self.kernel().body_kind(body.shape).map_err(kernel_error)?;
            if kind == BodyKind::Mesh && !options.format.takes_meshes() {
                return Err(invalid(format!(
                    "{} is a mesh body, which cannot be written to {} (only to STL, OBJ, BRep or 3MF)",
                    body.name,
                    options.format.as_str().to_uppercase()
                )));
            }
            // Curves only (mitcad#3360) reach here for STEP, IGES and BRep.
            if kind == BodyKind::Empty && !self.curves_only(body.shape) {
                return Err(invalid(format!("{} is empty", body.name)));
            }
            out.push(ExportBody {
                name: &body.name,
                // The STEP tree's parts too (`write_step_tree`).
                color: look_color(body.uid),
                shape: body.shape,
                placements,
                face_colors,
            });
        }
        // STEP keeps the design's components as its assemblies
        // (mitcad#1915, `step_tree`): each body at the occurrences written;
        // a design of its own bodies only as the design alone (mitcad#2861).
        // With annotations (mitcad#7236) one in the components'
        // coordinates is a tree too, of the bodies once each.
        let annotated = !placement.annotations.is_empty();
        if format == ExportFormat::Step && (design || annotated) {
            let paths: Vec<Vec<Vec<OccurrenceUid>>> = chosen
                .iter()
                .map(|b| instances_of(b.uid).iter().map(|i| i.path.clone()).collect())
                .collect();
            // A Reference Geometry body alone in a component keeps a part
            // of its own named after it (mitcad#3441).
            let own_products: Vec<bool> = chosen
                .iter()
                .map(|b| {
                    self.feature(b.uid.feature)
                        .is_some_and(|f| matches!(f.def, FeatureDef::ReferenceFaces(_)))
                })
                .collect();
            let mut report = AnnotationsWritten::default();
            let placed = if annotated {
                let shapes: Vec<(BodyUid, &K::Shape)> =
                    chosen.iter().map(|b| (b.uid, b.shape)).collect();
                self.placed_annotations(
                    &placement.annotations,
                    &shapes,
                    &paths,
                    !design,
                    &mut report,
                )
            } else {
                Vec::new()
            };
            let annotations = step_tree::TreeAnnotations {
                given: &placement.annotations,
                placed: &placed,
                views: design,
                report: &mut report,
            };
            let written = self.write_step_tree(
                path,
                &out,
                &own_products,
                &paths,
                frame,
                options,
                annotations,
            )?;
            if written {
                return Ok(Exported {
                    bodies: chosen.iter().map(|b| b.uid).collect(),
                    annotations: report,
                    ..Exported::default()
                });
            }
            if annotated {
                return Err(invalid(
                    "this geometry kernel writes no annotations: export without them",
                ));
            }
        }
        self.kernel()
            .write_file(path, &out, options)
            .map_err(kernel_error)?;
        Ok(Exported {
            bodies: chosen.iter().map(|b| b.uid).collect(),
            ..Exported::default()
        })
    }

    /// Whether a body is made of free curves only (a Reference Geometry of
    /// edges, mitcad#3360): no faces, and curves the kernel counts.
    pub(crate) fn curves_only(&self, shape: &K::Shape) -> bool {
        matches!(self.kernel().body_kind(shape), Ok(BodyKind::Empty))
            && self
                .kernel()
                .free_curve_count(shape)
                .is_ok_and(|count| count > 0)
    }

    /// The map from the design's coordinates into a coordinate system's
    /// frame (mitcad#1775), for an export in it: the inverse of the frame's
    /// placement in the design, a component's coordinate system where the
    /// component's first occurrence places it (as the view shows it). An
    /// error for another feature and for one without a frame at the
    /// timeline marker.
    pub fn export_frame(&self, uid: FeatureUid) -> Result<Transform, ModelError> {
        let entry = self
            .feature(uid)
            .ok_or_else(|| invalid("the coordinate system of the export does not exist"))?;
        if !matches!(entry.def, FeatureDef::CoordinateSystem(_)) {
            return Err(invalid(format!(
                "{} is not a coordinate system",
                entry.name
            )));
        }
        let Some(crate::datum::Datum::Plane(plane)) = self.datum(uid) else {
            return Err(invalid(format!(
                "{} has no frame at the timeline marker",
                entry.name
            )));
        };
        let normal = plane.normal();
        // Its axes as the columns: from the frame's coordinates into its
        // component's.
        let local = Transform {
            linear: std::array::from_fn(|r| [plane.x_axis[r], plane.y_axis[r], normal[r]]),
            translation: plane.origin,
        };
        let placed = match self.assembly().paths_to(entry.component).first() {
            Some(path) => self.path_transform(path).after(&local),
            None => local,
        };
        Ok(crate::assembly::inverse(&placed))
    }

    /// A body's triangle mesh for a mesh file: the kernel's within the
    /// tolerance, its edges split to `max_edge` (mitcad#734). An empty
    /// body, or one without triangles, is an error.
    #[doc(hidden)]
    pub fn export_mesh(
        &self,
        body: &BodyView<'_, K::Shape>,
        tolerance: &MeshTolerance,
    ) -> Result<TriangleMesh, ModelError> {
        self.export_mesh_with_faces(body, tolerance, false, None)
            .map(|(mesh, _)| mesh)
    }

    /// [`Document::export_mesh`], with `faces` each triangle's face too
    /// (mitcad#2385: its index in the kernel's face order, one per
    /// triangle; none without). With `relief` the relief of the body's print
    /// appearance on it (mitcad#6169).
    fn export_mesh_with_faces(
        &self,
        body: &BodyView<'_, K::Shape>,
        tolerance: &MeshTolerance,
        faces: bool,
        relief: Option<Relief<'_>>,
    ) -> Result<(TriangleMesh, Vec<u32>), ModelError> {
        let kind = self.kernel().body_kind(body.shape).map_err(kernel_error)?;
        if kind == BodyKind::Empty {
            return Err(invalid(format!("{} is empty", body.name)));
        }
        let failed =
            |e: crate::kernel::KernelError| invalid(body_failure(&body.name, body.uid, &e));
        let (mesh, faces) = if faces {
            let faced = self
                .kernel()
                .triangle_mesh_faces(body.shape, tolerance)
                .map_err(failed)?;
            if faced.faces.len() != faced.mesh.triangles.len() {
                return Err(invalid(format!(
                    "{}: the kernel gave the faces of {} triangles for {}",
                    body.name,
                    faced.faces.len(),
                    faced.mesh.triangles.len()
                )));
            }
            (faced.mesh, faced.faces)
        } else {
            let mesh = self
                .kernel()
                .triangle_mesh(body.shape, tolerance)
                .map_err(failed)?;
            (mesh, Vec::new())
        };
        if mesh.triangles.is_empty() {
            return Err(invalid(format!("{} has no triangles", body.name)));
        }
        let (mesh, faces) = match relief {
            Some(relief) if faces.len() == mesh.triangles.len() => self
                .print_relief(
                    body,
                    &mesh,
                    &faces,
                    relief.textures,
                    relief.down,
                    relief.warnings,
                )?
                .unwrap_or((mesh, faces)),
            _ => (mesh, faces),
        };
        let split =
            edges::split_long_edges_faced(mesh, faces, tolerance.max_edge, edges::MOST_TRIANGLES)
                .map_err(|e| {
                invalid(format!(
                    "{}: the maximum edge length {} mm would make more than {} triangles",
                    body.name, tolerance.max_edge, e.most
                ))
            })?;
        // A point that is no number is refused by the body's name
        // (mitcad#7906): a 3MF file would hold it as 0 and an STL file as
        // it is, which readers drop or fail on without a word.
        if !split.0.vertices.iter().flatten().all(|x| x.is_finite()) {
            return Err(invalid(format!(
                "{} cannot be written: its mesh has points without a position; hide the body to \
                 export the others",
                body.name
            )));
        }
        Ok(split)
    }

    /// The mesh of a body for a 3MF file (mitcad#2385), with each
    /// triangle's own colour, and the body's colour: `color` the body's as
    /// the view gives it. The faces with appearances of their own
    /// ([`Document::face_colors`]) colour their triangles where their
    /// display colour is not the body's; the body then has a colour of its
    /// own whatever `color` says (its appearance's display colour, else the
    /// look of a body without one), which its other triangles take.
    /// `supports`: the painting a slicer's dialect reads support marks as
    /// (mitcad#4406, `exchange/support_marks.rs`); with it, the triangles
    /// the body's Support Regions mark carry their states, and what they
    /// cannot mark any more goes to `warnings`. A face with a filament
    /// material of its own (mitcad#5758) colours its triangles in its
    /// colour even where that is the body's, and the third value gives
    /// each triangle's face material. With `alphas` (a slicer whose filament
    /// colours keep one, mitcad#6675), so does a face whose colour is kept
    /// with another alpha than the body's, and the third value gives the
    /// alphas too. `textures`: the relief of the body's print appearance
    /// (mitcad#6169), and down onto the bed in the body's coordinates when the export lays it there; colours and marks are of
    /// the triangles with it.
    #[allow(clippy::too_many_arguments)]
    fn colored_3mf_mesh(
        &self,
        body: &BodyView<'_, K::Shape>,
        tolerance: &MeshTolerance,
        color: Option<[f64; 3]>,
        supports: Option<&str>,
        alphas: bool,
        textures: Option<(Textures<'_>, Option<[f64; 3]>)>,
        warnings: &mut Vec<String>,
    ) -> Result<ColoredMesh, ModelError> {
        // Only a body with one leaves today's path.
        let textures = textures.filter(|_| self.print_appearance(body.uid).is_some());
        let face_colors = self.face_colors(body.uid);
        let marking = match supports {
            Some(_) => self.support_regions_on(body.uid),
            None => Vec::new(),
        };
        if face_colors.is_empty() && marking.is_empty() && textures.is_none() {
            let mesh = self.export_mesh(body, tolerance)?;
            let mesh = mitcad_3mf::Mesh {
                vertices: mesh.vertices,
                triangles: mesh.triangles,
                triangle_colors: Vec::new(),
                triangle_paint: Vec::new(),
            };
            return Ok((mesh, color, Vec::new()));
        }
        let relief = textures.map(|(textures, down)| Relief {
            textures,
            down,
            warnings: &mut *warnings,
        });
        let (mesh, faces) = self.export_mesh_with_faces(body, tolerance, true, relief)?;
        // The support marks on the triangles (mitcad#4406).
        let triangle_paint: Vec<mitcad_3mf::TrianglePaint> = match supports {
            Some(attribute) if !marking.is_empty() => self
                .support_paint(body, &marking, &mesh, &faces, attribute, warnings)
                .into_iter()
                .collect(),
            _ => Vec::new(),
        };
        if face_colors.is_empty() {
            let mesh = mitcad_3mf::Mesh {
                vertices: mesh.vertices,
                triangles: mesh.triangles,
                triangle_colors: Vec::new(),
                triangle_paint,
            };
            return Ok((mesh, color, Vec::new()));
        }
        let own = color.unwrap_or_else(|| {
            self.body_appearance(body.uid)
                .and_then(|id| self.appearance(id))
                .map_or_else(
                    || crate::appearance::Appearance::default().display_color(),
                    |a| a.display_color(),
                )
        });
        let bytes = |c: [f64; 3]| c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
        // The faces' filament materials (mitcad#5758): a face with one
        // keeps its colour on its triangles even when it is the body's, so
        // that its material is printed.
        let face_materials: BTreeMap<usize, String> = self
            .face_material_indices(body.uid)
            .into_iter()
            .flat_map(|(material, faces)| faces.into_iter().map(move |f| (f, material.clone())))
            .collect();
        // The alphas the faces' and the body's filament colours are kept
        // with (mitcad#6675): a face of the body's colour in another one
        // keeps its colour on its triangles too.
        let (face_alphas, own_alpha) = if alphas {
            (
                self.face_filament_alphas(body.uid),
                self.body_filament_alpha(body.uid),
            )
        } else {
            (BTreeMap::new(), None)
        };
        let by_face: BTreeMap<usize, [f64; 3]> = face_colors
            .iter()
            .filter(|f| {
                bytes(f.color) != bytes(own)
                    || face_materials.contains_key(&f.face)
                    || face_alphas.get(&f.face).copied() != own_alpha
            })
            .map(|f| (f.face, f.color))
            .collect();
        let colors: Vec<Option<[f64; 3]>> = faces
            .iter()
            .map(|f| by_face.get(&(*f as usize)).copied())
            .collect();
        let (triangle_colors, prints) = if colors.iter().any(Option::is_some) {
            // Each coloured triangle's face material and alpha.
            let prints: Vec<FacePrint> = faces
                .iter()
                .map(|f| {
                    let f = *f as usize;
                    if by_face.contains_key(&f) {
                        FacePrint {
                            material: face_materials.get(&f).cloned(),
                            alpha: face_alphas.get(&f).copied(),
                        }
                    } else {
                        FacePrint::default()
                    }
                })
                .collect();
            (colors, some_prints(prints))
        } else {
            (Vec::new(), Vec::new())
        };
        let mesh = mitcad_3mf::Mesh {
            vertices: mesh.vertices,
            triangles: mesh.triangles,
            triangle_colors,
            triangle_paint,
        };
        Ok((mesh, Some(own), prints))
    }

    /// An STL file of the bodies (mitcad#17): their triangle meshes as one
    /// solid, each body once per placement (in the design's coordinates,
    /// or once in its component's); turned onto the print bed face, the
    /// lowest point on the bed and centred on the plate, with `bed`'s turn
    /// (mitcad#731); text with `options.ascii`, in `options.unit`
    /// (mitcad#734). Each body's mesh is held once, and the file is
    /// written triangle by triangle from the meshes at their placements
    /// (mitcad#5116): neither a copy of every mesh at every placement nor
    /// the whole file is held in memory. The monitor stops it between
    /// bodies ([`Document::export_stopped`]). With `merge` (mitcad#5564),
    /// the solids are joined into one mesh first (`merge.rs`). With
    /// `textures` a body with a print appearance has its relief
    /// (mitcad#6169), one that is joined not.
    #[allow(clippy::too_many_arguments)]
    fn export_stl(
        &self,
        path: &str,
        chosen: &[&BodyView<'_, K::Shape>],
        tolerance: &MeshTolerance,
        options: &ExportOptions,
        placements: impl Fn(BodyUid) -> Vec<Transform>,
        on_bed: Option<&mut OnBed>,
        merge: bool,
        textures: Option<Textures<'_>>,
    ) -> Result<Exported, ModelError> {
        // The turn onto the bed, for the faces that lie on it.
        let turn = on_bed.as_ref().map(|bed| bed.transform);
        let mut warnings = Vec::new();
        let mut meshes: Vec<(TriangleMesh, Vec<Transform>)> = Vec::with_capacity(chosen.len());
        for body in chosen {
            self.export_stopped()?;
            let placed = placements(body.uid);
            let mesh = match textures {
                Some(textures) if self.print_appearance(body.uid).is_some() => {
                    let down = turn.map(|turn| down_on_bed(turn, placed.first()));
                    let relief = Relief {
                        textures,
                        down,
                        warnings: &mut warnings,
                    };
                    self.export_mesh_with_faces(body, tolerance, true, Some(relief))?
                        .0
                }
                _ => self.export_mesh(body, tolerance)?,
            };
            meshes.push((mesh, placed));
        }
        let mut exported = Exported {
            bodies: chosen.iter().map(|b| b.uid).collect(),
            warnings,
            ..Exported::default()
        };
        if merge {
            let name = Path::new(path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Mitcad");
            meshes = self.merged_stl_meshes(
                chosen,
                meshes,
                &placements,
                tolerance,
                name,
                textures.is_some(),
                &mut exported,
            )?;
        }
        let count: u64 = meshes.iter().fold(0, |count: u64, (mesh, placed)| {
            count.saturating_add((mesh.triangles.len() as u64).saturating_mul(placed.len() as u64))
        });
        // A binary file counts its triangles in 32 bits.
        if !options.ascii && count > u64::from(u32::MAX) {
            return Err(invalid(format!(
                "the bodies have {count} triangles, more than a binary STL file can hold: choose \
                 a coarser refinement, fewer bodies or a text STL file"
            )));
        }
        // On the print bed (mitcad#731): a turn keeps the triangles facing
        // out; settled without one too (mitcad#1109).
        let mut moved = None;
        if let Some(on_bed) = on_bed
            && let Some(turn) = bed::turn_to_settle(on_bed.transform, on_bed.settle)
        {
            let placed_points = meshes.iter().flat_map(|(mesh, placed)| {
                placed
                    .iter()
                    .flat_map(move |p| mesh.vertices.iter().map(move |v| p.apply_point(*v)))
            });
            let settled = bed::settled(&turn, placed_points, on_bed.plate, on_bed.settle);
            on_bed.transform = Some(settled);
            moved = Some(settled);
        }
        // A vertex at a placement: on the bed, in the file's unit
        // (mitcad#734).
        let scale = 1.0 / options.unit.millimeters();
        let at = |placement: &Transform, v: [f64; 3]| {
            let mut p = placement.apply_point(v);
            if let Some(moved) = &moved {
                p = moved.apply_point(p);
            }
            if scale != 1.0 {
                p = p.map(|x| x * scale);
            }
            p
        };
        let at = &at;
        let triangles = meshes.iter().flat_map(|(mesh, placed)| {
            placed.iter().flat_map(move |placement| {
                let corners: Vec<[f64; 3]> =
                    mesh.vertices.iter().map(|v| at(placement, *v)).collect();
                // A mirroring placement would turn the triangles inside out.
                let mirrored = placement.determinant() < 0.0;
                mesh.triangles.iter().map(move |t| {
                    let [a, b, c] = t.map(|i| corners[i as usize]);
                    if mirrored { [a, c, b] } else { [a, b, c] }
                })
            })
        });
        let name = Path::new(path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Mitcad");
        let cannot = |e: std::io::Error| invalid(format!("cannot write {path}: {e}"));
        let mut out = std::io::BufWriter::new(std::fs::File::create(path).map_err(cannot)?);
        let count = usize::try_from(count).unwrap_or(usize::MAX);
        stl::write_to(&mut out, name, options.ascii, count, triangles).map_err(cannot)?;
        std::io::Write::flush(&mut out).map_err(cannot)?;
        // Longer than many readers can measure (mitcad#7906): said, as the
        // file is whole and others read it.
        let bytes = out.get_ref().metadata().map_err(cannot)?.len();
        exported.warnings.extend(stl::too_long_for_readers(bytes));
        Ok(exported)
    }

    /// An OBJ file of the model's meshes (mitcad#734): each body's mesh
    /// split to the longest edge, made a mesh body
    /// ([`Kernel::triangle_body`]) and written by the kernel at its
    /// `placed` placements, which `on_bed`'s turn moves onto the print bed
    /// face, the lowest point on the bed and centred on the plate, as STL
    /// does (mitcad#731). The kernel scales to `options.unit`.
    #[allow(clippy::too_many_arguments)]
    fn export_obj_meshes(
        &self,
        path: &str,
        chosen: &[&BodyView<'_, K::Shape>],
        placed: &[Vec<BodyPlacement>],
        tolerance: &MeshTolerance,
        options: &ExportOptions,
        color: impl Fn(BodyUid) -> Option<[f64; 3]>,
        on_bed: Option<&mut OnBed>,
    ) -> Result<Exported, ModelError> {
        let mut meshes = Vec::with_capacity(chosen.len());
        let mut colored = Vec::with_capacity(chosen.len());
        for body in chosen {
            // Stopped by the monitor between bodies (mitcad#5116).
            self.export_stopped()?;
            let (mesh, shape, faces) = self.obj_mesh_body(body, tolerance, color(body.uid))?;
            meshes.push((mesh, shape));
            colored.push(faces);
        }
        let mut placed = placed.to_vec();
        // On the print bed (mitcad#731): every placement moved alike, as
        // the bodies are one piece; settled without a turn too
        // (mitcad#1109).
        if let Some(on_bed) = on_bed
            && let Some(turn) = bed::turn_to_settle(on_bed.transform, on_bed.settle)
        {
            // The placed vertices one after another, not gathered
            // (mitcad#5116).
            let points = meshes
                .iter()
                .zip(&placed)
                .flat_map(|((mesh, _), placements)| {
                    let own = placements.is_empty().then(|| mesh.vertices.iter().copied());
                    own.into_iter()
                        .flatten()
                        .chain(placements.iter().flat_map(move |placement| {
                            mesh.vertices
                                .iter()
                                .map(move |v| placement.transform.apply_point(*v))
                        }))
                });
            let moved = bed::settled(&turn, points, on_bed.plate, on_bed.settle);
            for placements in &mut placed {
                if placements.is_empty() {
                    placements.push(BodyPlacement {
                        transform: Transform::IDENTITY,
                        name: String::new(),
                    });
                }
                for placement in placements.iter_mut() {
                    placement.transform = moved.after(&placement.transform);
                }
            }
            on_bed.transform = Some(moved);
        }
        let out: Vec<ExportBody<'_, K::Shape>> = chosen
            .iter()
            .zip(&meshes)
            .zip(&placed)
            .zip(&colored)
            .map(|(((body, (_, shape)), placements), faces)| ExportBody {
                name: &body.name,
                color: color(body.uid),
                shape,
                placements,
                // The faces' own colours as materials (mitcad#3837).
                face_colors: faces,
            })
            .collect();
        self.kernel()
            .write_file(path, &out, options)
            .map_err(kernel_error)?;
        Ok(Exported {
            bodies: chosen.iter().map(|b| b.uid).collect(),
            ..Exported::default()
        })
    }

    /// A body's mesh for an OBJ file made a mesh body: one face, or, where
    /// faces have appearances of their own whose display colours are not
    /// the body's `color` (Print Regions' colours, mitcad#3837), a face for
    /// the body's colour and one for each such colour, written as the
    /// faces' materials; with those faces' colours (by their index).
    fn obj_mesh_body(
        &self,
        body: &BodyView<'_, K::Shape>,
        tolerance: &MeshTolerance,
        color: Option<[f64; 3]>,
    ) -> Result<(TriangleMesh, K::Shape, Vec<FaceColor>), ModelError> {
        let failed = |e: crate::kernel::KernelError| invalid(format!("{}: {e}", body.name));
        let key = |c: [f64; 3]| c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
        let own = color.map(key);
        let by_face: BTreeMap<usize, [f64; 3]> = self
            .face_colors(body.uid)
            .into_iter()
            .filter(|f| Some(key(f.color)) != own)
            .map(|f| (f.face, f.color))
            .collect();
        if by_face.is_empty() {
            let mesh = self.export_mesh(body, tolerance)?;
            let shape = self
                .kernel()
                .triangle_body(&mesh.vertices, &mesh.triangles)
                .map_err(failed)?;
            return Ok((mesh, shape, Vec::new()));
        }
        let (mesh, faces) = self.export_mesh_with_faces(body, tolerance, true, None)?;
        // The triangles by colour, the body's first.
        type Group = (Option<[f64; 3]>, Vec<[u32; 3]>);
        let mut groups: BTreeMap<Option<[u8; 3]>, Group> = BTreeMap::new();
        for (triangle, face) in mesh.triangles.iter().zip(&faces) {
            let face_color = by_face.get(&(*face as usize)).copied();
            groups
                .entry(face_color.map(key))
                .or_insert_with(|| (face_color, Vec::new()))
                .1
                .push(*triangle);
        }
        let mut shapes = Vec::with_capacity(groups.len());
        let mut colors = Vec::new();
        for (face, (face_color, triangles)) in groups.into_values().enumerate() {
            let part = crate::mesh_tools::submesh(
                &TriangleMesh {
                    vertices: mesh.vertices.clone(),
                    triangles,
                },
                |_| true,
            );
            shapes.push(
                self.kernel()
                    .triangle_body(&part.vertices, &part.triangles)
                    .map_err(failed)?,
            );
            if let Some(face_color) = face_color {
                colors.push(FaceColor {
                    face,
                    color: face_color,
                });
            }
        }
        let shape = if shapes.len() == 1 {
            shapes.pop().expect("one face")
        } else {
            self.kernel().compound(&shapes).map_err(failed)?
        };
        Ok((mesh, shape, colors))
    }

    /// A 3MF file of the bodies (mitcad#13): each body's triangle mesh a
    /// part, placed by `placements` (the visible occurrences of its
    /// component, all of them when none is visible), named after the body,
    /// in its colour. Sheet and empty bodies are an error when chosen, and
    /// left out when all bodies are written (`all`). With `print` (a
    /// slicer, and the occurrence paths of a body's placements, in
    /// `placements` order), each body's effective print settings go with
    /// it in the slicer's dialect (mitcad#640, `crate::print_files`); a
    /// body whose placements print otherwise is one part per group of
    /// placements that print alike, each with its group's settings
    /// (mitcad#1061). On the print bed, each
    /// of the `pieces`' placements turns with its piece's turn onto its
    /// print bed face, the lowest point on the bed and the middle over the
    /// plate's centre (mitcad#731), the pieces turned set side by side
    /// along X (mitcad#856); each piece is an object of the build when
    /// there are several. The meshes stay as the kernel made them. The
    /// model is in `unit`, its meshes and placements scaled to it
    /// (mitcad#734). A slicer's project not put on the bed (no `pieces`)
    /// is moved as a whole in X and Y over the printer's plate when
    /// `centre` (mitcad#1596, [`Document::centre_on_plate`]).
    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::type_complexity)]
    fn export_3mf(
        &self,
        path: &str,
        chosen: &[&BodyView<'_, K::Shape>],
        all: bool,
        tolerance: &MeshTolerance,
        unit: LengthUnit,
        color: impl Fn(BodyUid) -> Option<[f64; 3]>,
        placements: impl Fn(BodyUid) -> Vec<Transform>,
        print: Option<PrintSide<'_>>,
        pieces: Option<&mut Vec<bed::Piece>>,
        centre: bool,
        merge: bool,
        textures: Option<Textures<'_>>,
    ) -> Result<Exported, ModelError> {
        let model_name = Path::new(path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Mitcad")
            .to_owned();
        let dialect = print.as_ref().map(|(d, ..)| *d);
        let on_bed = pieces.is_some();
        // The nozzles assigned to the build's filaments (mitcad#6676), or
        // those of the plates its bodies print on.
        let nozzles = match &print {
            Some((_, paths, _)) => {
                let placed: Vec<(BodyUid, Option<Vec<OccurrenceUid>>)> = chosen
                    .iter()
                    .flat_map(|b| paths(b.uid).into_iter().map(move |path| (b.uid, path)))
                    .collect();
                self.build_nozzles(&placed)
            }
            None => Some(&[][..]),
        };
        let mut built = self.build_3mf(
            model_name,
            chosen,
            all,
            tolerance,
            unit,
            color,
            placements,
            print,
            pieces,
            ThreeMfPlate::default(),
            merge,
            textures,
        )?;
        // A slicer's project lies on the printer's plate (mitcad#1596).
        if dialect.is_some() && !on_bed && centre {
            self.centre_on_plate(&mut built.model, unit);
        }
        // The design's filament changes at print heights (mitcad#1596), and
        // for Bambu Studio a plate that carries the nozzles (mitcad#6676).
        let none = BTreeMap::new();
        let build =
            nozzles
                .filter(|n| !n.is_empty())
                .map(|nozzles| crate::print_files::ExportPlate {
                    name: "",
                    objects: (0..built.model.objects.len().max(1)).collect(),
                    values: &none,
                    nozzles,
                    build: true,
                });
        let mut exported = self.write_3mf(path, built, dialect, build.as_slice(), &[None])?;
        if nozzles.is_none() && exported.delivery == Some(crate::print_files::Delivery::Project) {
            let said = match dialect {
                Some(crate::print_keys::Dialect::BambuStudio) => crate::print_files::NOZZLES_DIFFER,
                _ => crate::print_files::NOZZLES_LEFT_OUT,
            };
            exported.warnings.push(said.to_owned());
        }
        Ok(exported)
    }

    /// Moves every placement of a slicer's 3MF model alike in X and Y so
    /// that the box of the placed meshes is centred over the printer's
    /// plate ([`Document::plate_centre`]; `unit` the model's), as the
    /// slicer would arrange it (mitcad#1596). A slicer's project keeps its
    /// objects where the file puts them, in the bed's coordinates: the
    /// design's origin is no place on the bed, and a body at it (a box from
    /// the origin) lies at the bed's corner, its skirt or brim outside the
    /// printable area, which the Bambu family's slicers refuse. The
    /// bodies' arrangement and heights stay as designed.
    fn centre_on_plate(&self, model: &mut mitcad_3mf::Model, unit: LengthUnit) {
        let scale = 1.0 / unit.millimeters();
        let plate = self.plate_centre().map(|c| c * scale);
        let mut min = [f64::INFINITY; 2];
        let mut max = [f64::NEG_INFINITY; 2];
        for part in &model.parts {
            for placement in &part.placements {
                for vertex in &part.mesh.vertices {
                    let [x, y, _] = placement.apply(*vertex);
                    min = [min[0].min(x), min[1].min(y)];
                    max = [max[0].max(x), max[1].max(y)];
                }
            }
        }
        if !min.iter().chain(&max).all(|v| v.is_finite()) {
            return;
        }
        let shift = [
            plate[0] - (min[0] + max[0]) / 2.0,
            plate[1] - (min[1] + max[1]) / 2.0,
        ];
        for part in &mut model.parts {
            for placement in &mut part.placements {
                placement.translation[0] += shift[0];
                placement.translation[1] += shift[1];
            }
        }
    }

    /// The model of a 3MF file of the bodies as [`Document::export_3mf`]
    /// writes it, without the slicer's settings: its parts and objects,
    /// each part's effective settings (with `print`) and what is written.
    /// `plate` gives the print plate whose settings the bodies take
    /// (mitcad#1050; none: each body its own plate's) and the move of the
    /// placements onto that plate's place in the file (before the unit's
    /// scale). With `merge` (mitcad#5564) the parts are one part before they
    /// go on the bed (`merge.rs`).
    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::type_complexity)]
    pub(crate) fn build_3mf(
        &self,
        model_name: String,
        chosen: &[&BodyView<'_, K::Shape>],
        all: bool,
        tolerance: &MeshTolerance,
        unit: LengthUnit,
        color: impl Fn(BodyUid) -> Option<[f64; 3]>,
        placements: impl Fn(BodyUid) -> Vec<Transform>,
        print: Option<PrintSide<'_>>,
        pieces: Option<&mut Vec<bed::Piece>>,
        plate: ThreeMfPlate<'_>,
        merge: bool,
        textures: Option<Textures<'_>>,
    ) -> Result<Built3mf, ModelError> {
        // The turn onto the bed of each body's first placement on it, for
        // the faces that lie there (mitcad#6169).
        let mut turns: BTreeMap<usize, (usize, Option<Transform>)> = BTreeMap::new();
        if textures.is_some() {
            for piece in pieces.as_deref().into_iter().flatten() {
                for (body, placement) in &piece.members {
                    turns
                        .entry(*body)
                        .or_insert((*placement, piece.plan.transform));
                }
            }
        }
        let job = print.as_ref().map(|(_, _, job)| *job);
        // The painting the slicer reads support marks as (mitcad#4406).
        let supports = print
            .as_ref()
            .and_then(|(dialect, _, _)| support_marks::support_attribute(*dialect));
        // Whether its filaments' colours keep an alpha (mitcad#6675).
        let alphas = print
            .as_ref()
            .is_some_and(|(dialect, _, _)| crate::print_files::keeps_alpha(*dialect));
        let settings_of = |body: BodyUid, path: Option<Vec<OccurrenceUid>>| {
            let target = crate::document::PrintTarget::Body(body, path);
            let base = match plate.plate {
                Some(on) => self.effective_print_on(&target, Some(on)),
                None => self.effective_print(&target),
            };
            // The print job's material for the body (mitcad#2008).
            match job.and_then(|job| job.get(&body)) {
                Some(choice) => self.job_print(base, body, choice.as_deref()),
                None => base,
            }
        };
        let mut exported = Exported::default();
        let mut parts = Vec::with_capacity(chosen.len());
        // Each part's placements in the design (mitcad#1643).
        let mut design: Vec<Vec<Transform>> = Vec::with_capacity(chosen.len());
        // Each part's triangles' face filaments (mitcad#5758, mitcad#6675).
        let mut face_prints: Vec<Vec<FacePrint>> = Vec::with_capacity(chosen.len());
        // With a slicer's settings, each part's effective ones (mitcad#640,
        // mitcad#1061), in `parts` order.
        let mut settings: Vec<crate::document::EffectivePrint> = Vec::new();
        // Where each body's placements went: per placement, its part and
        // its index in that part's placements (sheet and empty bodies have
        // none).
        let mut part_of: Vec<Vec<(usize, usize)>> = Vec::with_capacity(chosen.len());
        for body in chosen {
            // Stopped by the monitor between bodies (mitcad#5116): the
            // memory guard of model commands stops a model of thousands of
            // meshes before the process runs out of memory.
            self.export_stopped()?;
            part_of.push(Vec::new());
            let kind = self.kernel().body_kind(body.shape).map_err(kernel_error)?;
            if matches!(kind, BodyKind::Sheet | BodyKind::Empty) {
                let why = format!("a {} body", kind.as_str());
                if !all {
                    return Err(invalid(format!(
                        "{} is {why}; 3MF takes solids and mesh bodies",
                        body.name
                    )));
                }
                exported.skipped.push((body.uid, why));
                continue;
            }
            // With the colours of faces coloured on their own on their
            // triangles (mitcad#2385), and for a slicer that reads them the
            // support marks of the body's Support Regions (mitcad#4406).
            let designed = placements(body.uid);
            // (`part_of` has one entry more by now: this body's place.)
            let down = turns
                .get(&(part_of.len() - 1))
                .map(|(placement, turn)| down_on_bed(*turn, designed.get(*placement)));
            let (mut mesh, part_color, prints) = self.colored_3mf_mesh(
                body,
                tolerance,
                color(body.uid),
                supports,
                alphas,
                textures.map(|t| (t, down)),
                &mut exported.warnings,
            )?;
            let placed: Vec<mitcad_3mf::Placement> = designed
                .iter()
                .map(|t| mitcad_3mf::Placement {
                    linear: t.linear,
                    translation: t.translation,
                })
                .collect();
            exported.bodies.push(body.uid);
            exported.meshes.push(MeshSummary {
                triangles: mesh.triangles.len(),
                volume: mesh.volume(),
            });
            // The placements grouped by the settings they print with
            // (mitcad#1061): a material or a value of an occurrence or of a
            // component up a placement's path makes it print otherwise than
            // another, so each group is a part of its own, with its own
            // filament slot and values; without a slicer's settings, all of
            // them are one part.
            let paths = print
                .as_ref()
                .map(|(_, paths_of, _)| paths_of(body.uid))
                .unwrap_or_default();
            let mut groups: Vec<(Option<crate::document::EffectivePrint>, Vec<usize>)> = Vec::new();
            for (k, _) in placed.iter().enumerate() {
                let effective = print
                    .as_ref()
                    .map(|_| settings_of(body.uid, paths.get(k).cloned().flatten()));
                let alike = groups
                    .iter_mut()
                    .find(|(group, _)| match (group, &effective) {
                        (Some(a), Some(b)) => same_print(a, b),
                        _ => true,
                    });
                match alike {
                    Some((_, members)) => members.push(k),
                    None => groups.push((effective, vec![k])),
                }
            }
            if groups.is_empty() {
                groups.push((
                    print
                        .as_ref()
                        .map(|_| settings_of(body.uid, paths.first().cloned().flatten())),
                    Vec::new(),
                ));
            }
            let split = groups.len() > 1;
            let count = groups.len();
            let mut here = vec![(0, 0); placed.len()];
            for (g, (effective, members)) in groups.into_iter().enumerate() {
                let name = if split {
                    // The group's occurrences, the first three named.
                    let names: Vec<String> = members
                        .iter()
                        .filter_map(|&k| paths.get(k).cloned().flatten())
                        .map(|path| self.assembly().path_name(&path))
                        .filter(|name| !name.is_empty())
                        .collect();
                    match names.len() {
                        0 => body.name.clone(),
                        1..=3 => format!("{} ({})", body.name, names.join(", ")),
                        n => format!(
                            "{} ({} and {} more)",
                            body.name,
                            names[..3].join(", "),
                            n - 3
                        ),
                    }
                } else {
                    body.name.clone()
                };
                for (i, &k) in members.iter().enumerate() {
                    here[k] = (parts.len(), i);
                }
                if let Some(effective) = effective {
                    settings.push(effective);
                }
                exported.parts.push((body.uid, name.clone()));
                design.push(members.iter().map(|&k| designed[k]).collect());
                face_prints.push(prints.clone());
                parts.push(mitcad_3mf::Part {
                    name,
                    color: part_color,
                    // The last group takes the mesh, the others a copy.
                    mesh: if g + 1 == count {
                        std::mem::take(&mut mesh)
                    } else {
                        mesh.clone()
                    },
                    placements: members.iter().map(|&k| placed[k]).collect(),
                    metadata: Vec::new(),
                });
            }
            if let Some(last) = part_of.last_mut() {
                *last = here;
            }
        }
        if parts.is_empty() {
            return Err(invalid("there are no solid or mesh bodies to export"));
        }
        // The bodies as one part (mitcad#5564).
        if merge {
            self.merge_3mf_parts(
                &model_name,
                chosen,
                &placements,
                tolerance,
                &mut parts,
                &mut design,
                &mut face_prints,
                &mut settings,
                &mut part_of,
                textures.is_some(),
                alphas,
                &mut exported,
            )?;
        }
        // On the print bed (mitcad#731): each piece's placements moved
        // alike by its turn, as its bodies are one object; the pieces
        // turned side by side, and several pieces the build's objects
        // (mitcad#856).
        let mut objects = Vec::new();
        if let Some(pieces) = pieces {
            // Each piece's placements in the file: (part, placement).
            // Each once: the bodies as one part have one (mitcad#5564).
            let placed: Vec<Vec<(usize, usize)>> = pieces
                .iter()
                .map(|piece| {
                    let mut seen = BTreeSet::new();
                    piece
                        .members
                        .iter()
                        .filter_map(|&(b, k)| part_of.get(b).and_then(|p| p.get(k)).copied())
                        .filter(|member| seen.insert(*member))
                        .collect()
                })
                .collect();
            // A piece's placed vertices, one after another (mitcad#5116:
            // not gathered, as a whole design on the bed is every mesh at
            // every placement).
            fn placed_points<'a>(
                parts: &'a [mitcad_3mf::Part],
                members: &'a [(usize, usize)],
            ) -> impl Iterator<Item = [f64; 3]> + 'a {
                members.iter().flat_map(move |&(p, k)| {
                    let placement = parts[p].placements[k];
                    parts[p]
                        .mesh
                        .vertices
                        .iter()
                        .map(move |v| placement.apply(*v))
                })
            }
            let mut moved: Vec<Option<Transform>> = pieces
                .iter()
                .zip(&placed)
                .map(|(piece, members)| {
                    let settle = piece.plan.settle;
                    bed::turn_to_settle(piece.plan.transform, settle).map(|turn| {
                        bed::settled(
                            &turn,
                            placed_points(&parts, members),
                            piece.plan.plate,
                            settle,
                        )
                    })
                })
                .collect();
            // Side by side along X, the row centred on the plate (only when
            // the pieces are centred, mitcad#1109); a row wider than the bed
            // wraps into rows along Y, the rows centred on the plate too
            // (mitcad#1316), and pieces that still do not fit are named in
            // a warning.
            let turned: Vec<usize> = moved
                .iter()
                .zip(&placed)
                .enumerate()
                .filter(|(_, (t, members))| t.is_some() && !members.is_empty())
                .map(|(i, _)| i)
                .collect();
            // The x range of a piece's placements moved by `t`.
            let x_span = |t: Transform, members: &[(usize, usize)]| -> (f64, f64) {
                placed_points(&parts, members)
                    .map(|p| t.apply_point(p)[0])
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
                        (lo.min(x), hi.max(x))
                    })
            };
            let centred = pieces.iter().all(|piece| piece.plan.settle.center);
            if turned.len() > 1 && centred {
                // Each piece's box in X and Y as it lies now, widened by how
                // far its first layer reaches past it (its brim, mitcad#1491),
                // and the clearance between two such boxes.
                let spans: Vec<[(f64, f64); 2]> = turned
                    .iter()
                    .map(|&i| {
                        let t = moved[i].unwrap_or(Transform::IDENTITY);
                        let empty = (f64::INFINITY, f64::NEG_INFINITY);
                        let [x, y] = placed_points(&parts, &placed[i])
                            .map(|p| t.apply_point(p))
                            .fold([empty, empty], |[x, y], p| {
                                [
                                    (x.0.min(p[0]), x.1.max(p[0])),
                                    (y.0.min(p[1]), y.1.max(p[1])),
                                ]
                            });
                        let m = pieces[i].margin;
                        [(x.0 - m, x.1 + m), (y.0 - m, y.1 + m)]
                    })
                    .collect();
                let gap = pieces[turned[0]].spacing;
                let bed_size = self.plate_size();
                let rows = bed::wrap_rows(&spans, bed_size[0], gap);
                let centre = pieces[turned[0]].plan.plate;
                let width = |row: &[usize]| -> f64 {
                    row.iter()
                        .map(|&k| spans[k][0].1 - spans[k][0].0)
                        .sum::<f64>()
                        + gap * (row.len() - 1) as f64
                };
                let depth = |row: &[usize]| -> f64 {
                    row.iter()
                        .map(|&k| spans[k][1].1 - spans[k][1].0)
                        .fold(0.0, f64::max)
                };
                let total_depth =
                    rows.iter().map(|row| depth(row)).sum::<f64>() + gap * (rows.len() - 1) as f64;
                let mut row_start = centre[1] - total_depth / 2.0;
                for row in &rows {
                    let mut cursor = centre[0] - width(row) / 2.0;
                    let middle = row_start + depth(row) / 2.0;
                    for &k in row {
                        let ((lo, hi), (y_lo, y_hi)) = (spans[k][0], spans[k][1]);
                        // One row stays where the pieces lie in Y.
                        let dy = if rows.len() > 1 {
                            middle - (y_lo + y_hi) / 2.0
                        } else {
                            0.0
                        };
                        if let Some(t) = moved[turned[k]].as_mut() {
                            *t = Transform::translation([cursor - lo, dy, 0.0]).after(t);
                        }
                        cursor += hi - lo + gap;
                    }
                    row_start += depth(row) + gap;
                }
                let widest = rows.iter().map(|row| width(row)).fold(0.0, f64::max);
                if widest > bed_size[0] + bed::FIT || total_depth > bed_size[1] + bed::FIT {
                    let brims = turned.iter().any(|&i| pieces[i].margin > 0.0);
                    exported.warnings.push(format!(
                        "the {} pieces do not fit on the {:.0} x {:.0} mm bed (they take {:.0} x \
                         {:.0} mm{}): arrange them in the slicer, or put some on another plate",
                        turned.len(),
                        bed_size[0],
                        bed_size[1],
                        widest,
                        total_depth,
                        if brims { " with their brims" } else { "" }
                    ));
                }
            }
            // Not centred, the further copies of a print plate's item
            // (mitcad#1311) each beside the one before it along X, from the
            // first copy's place, as far apart as neighbours in a row
            // (beyond their brims, mitcad#1491): the copies would otherwise
            // lie in one place. The other pieces keep theirs.
            if !centred {
                for (i, piece) in pieces.iter().enumerate().skip(1) {
                    if !piece.copy || placed[i].is_empty() || placed[i - 1].is_empty() {
                        continue;
                    }
                    let before: Transform = moved[i - 1].unwrap_or(Transform::IDENTITY);
                    let here: Transform = moved[i].unwrap_or(Transform::IDENTITY);
                    let (_, end) = x_span(before, &placed[i - 1]);
                    let (start, _) = x_span(here, &placed[i]);
                    if end.is_finite() && start.is_finite() {
                        let gap = pieces[i - 1].margin + piece.spacing + piece.margin;
                        moved[i] = Some(
                            Transform::translation([end + gap - start, 0.0, 0.0]).after(&here),
                        );
                    }
                }
            }
            for ((piece, members), t) in pieces.iter_mut().zip(&placed).zip(&moved) {
                if let Some(t) = t {
                    let outer = mitcad_3mf::Placement {
                        linear: t.linear,
                        translation: t.translation,
                    };
                    for &(p, k) in members {
                        let placement = &mut parts[p].placements[k];
                        *placement = outer.after(placement);
                    }
                    piece.plan.transform = Some(*t);
                }
            }
            for (piece, members) in pieces.iter().zip(placed) {
                if !members.is_empty() {
                    objects.push(mitcad_3mf::BuildObject {
                        name: piece.name.clone().unwrap_or_else(|| model_name.clone()),
                        components: members,
                    });
                }
            }
            // One object is the model's own.
            if objects.len() < 2 {
                objects.clear();
            }
        }
        // On a print plate's place in a file of several plates
        // (mitcad#1050): every placement moved alike.
        if plate.shift != [0.0, 0.0] {
            for part in &mut parts {
                for placement in &mut part.placements {
                    placement.translation[0] += plate.shift[0];
                    placement.translation[1] += plate.shift[1];
                }
            }
        }
        // In the file's unit (mitcad#734): the meshes and the placements'
        // moves scaled, the turns as they are.
        let scale = 1.0 / unit.millimeters();
        if scale != 1.0 {
            for part in &mut parts {
                for vertex in &mut part.mesh.vertices {
                    *vertex = vertex.map(|v| v * scale);
                }
                for placement in &mut part.placements {
                    placement.translation = placement.translation.map(|v| v * scale);
                }
            }
        }
        let model = mitcad_3mf::Model {
            name: model_name,
            parts,
            objects,
            unit: three_mf(unit),
            application: mitcad_appinfo::program(),
            ..mitcad_3mf::Model::default()
        };
        Ok(Built3mf {
            model,
            settings,
            exported,
            design,
            face_prints,
        })
    }

    /// Writes a model [`Document::build_3mf`] made: with a slicer's
    /// `dialect`, each part's effective settings in its dialect
    /// (mitcad#640, mitcad#1061: of its group of placements), on the print
    /// `plates` the file holds (mitcad#1050; none: one plate of every
    /// object), with the filament changes at print heights of each plate
    /// (mitcad#1596): `plate_ids` gives each plate's id in `plates` order
    /// (one entry, none, for a file without plates: the design's own
    /// schedule).
    pub(crate) fn write_3mf(
        &self,
        path: &str,
        built: Built3mf,
        dialect: Option<crate::print_keys::Dialect>,
        plates: &[crate::print_files::ExportPlate<'_>],
        plate_ids: &[Option<&str>],
    ) -> Result<Exported, ModelError> {
        let Built3mf {
            mut model,
            settings,
            mut exported,
            design,
            face_prints,
        } = built;
        // Filament changes without a slicer's settings (mitcad#1596): the
        // events are a slicer's project's.
        if dialect.is_none()
            && plate_ids
                .iter()
                .any(|id| !self.plate_schedule(*id).is_empty())
        {
            exported.warnings.push(
                "the filament changes at print heights go into a slicer's project: give the \
                 slicer (dialect) to write them"
                    .to_owned(),
            );
        }
        // The slicer's settings (mitcad#640): each part's effective ones
        // (mitcad#1061: of its group of placements).
        if let Some(dialect) = dialect {
            // The filaments of each part's faces coloured on their own
            // (mitcad#4348), with their colours, the alphas these are kept
            // with (mitcad#6675) and the faces' own materials (mitcad#5758).
            let paints: Vec<(Vec<PaintKey>, Vec<crate::document::EffectivePrint>)> = model
                .parts
                .iter()
                .zip(&settings)
                .zip(&exported.parts)
                .enumerate()
                .map(|(p, ((part, settings), (uid, _)))| {
                    let prints = face_prints.get(p).map_or(&[][..], Vec::as_slice);
                    self.paint_filaments(*uid, settings, &part.mesh.triangle_colors, prints)
                })
                .collect();
            let parts: Vec<crate::print_files::ExportPart<'_>> = model
                .parts
                .iter()
                .zip(&settings)
                .zip(&paints)
                .map(
                    |((part, settings), (_, paints))| crate::print_files::ExportPart {
                        name: &part.name,
                        settings,
                        triangles: part.mesh.triangles.len(),
                        placements: part.placements.len(),
                        paints,
                    },
                )
                .collect();
            // The build's objects and their parts (mitcad#856).
            let objects: Vec<crate::print_files::ExportObject<'_>> = model
                .objects
                .iter()
                .map(|object| {
                    let mut used: Vec<usize> = object.components.iter().map(|c| c.0).collect();
                    used.sort_unstable();
                    used.dedup();
                    crate::print_files::ExportObject {
                        name: &object.name,
                        parts: used,
                    }
                })
                .collect();
            // The plates' filament changes at print heights, placed on
            // their layers (mitcad#1596).
            // The build's plate (mitcad#6676) is none of the design's.
            let own = if plates.iter().any(|p| p.build) {
                &plates[..0]
            } else {
                plates
            };
            let changes =
                self.layer_events(&model, &settings, own, plate_ids, &design, &mut exported);
            // The printer's extruders as the slicer's own preset of it has
            // them (mitcad#2207), and the nozzle values the design's
            // printer lacks (mitcad#5785).
            let slicer_printer = self.slicer_printer(dialect, settings.first());
            // With the purge volumes set by hand (mitcad#705), on the
            // plates (mitcad#1050).
            let written = crate::print_files::export_print(
                dialect,
                &model.name,
                &parts,
                &objects,
                &self.state().purge_volumes,
                plates,
                &changes,
                &slicer_printer,
            );
            exported.layer_events = written.layer_events;
            exported.delivery = Some(written.delivery);
            // The nozzle assignments another slicer does not get
            // (mitcad#6676).
            if dialect != crate::print_keys::Dialect::BambuStudio
                && written.delivery == crate::print_files::Delivery::Project
                && plates.iter().any(|p| !p.nozzles.is_empty())
            {
                exported
                    .warnings
                    .push(crate::print_files::NOZZLES_LEFT_OUT.to_owned());
            }
            if let Some(application) = written.application {
                model.application = application;
            }
            model.metadata = written.metadata;
            model.namespaces = written.namespaces;
            model.files = written.files;
            for (part, metadata) in model.parts.iter_mut().zip(written.part_metadata) {
                part.metadata = metadata;
            }
            // The slicer's painting of the faces coloured on their own
            // (mitcad#4348): each such triangle in its colour's filament
            // slot, beside its core colour and the support painting
            // (mitcad#4406). A slot past the last state a slicer paints
            // ([`mitcad_3mf::paint::MAX_STATE`]) leaves its triangles on
            // the body's own filament.
            if let Some(attribute) = written.paint_attribute {
                let mut beyond = false;
                for (p, ((part, (keys, _)), slots)) in model
                    .parts
                    .iter_mut()
                    .zip(&paints)
                    .zip(&written.paint_slots)
                    .enumerate()
                {
                    if slots.is_empty() || part.mesh.triangle_colors.is_empty() {
                        continue;
                    }
                    let prints = face_prints.get(p).map_or(&[][..], Vec::as_slice);
                    let own = settings.get(p).map(|s| s.material.as_str());
                    let values = part
                        .mesh
                        .triangle_colors
                        .iter()
                        .enumerate()
                        .map(|(t, color)| {
                            let Some(slot) = color
                                .map(|c| paint_key(prints, t, c, own))
                                .and_then(|key| keys.iter().position(|k| *k == key))
                                .and_then(|k| slots.get(k))
                            else {
                                return String::new();
                            };
                            let value = u8::try_from(slot + 1)
                                .ok()
                                .and_then(mitcad_3mf::paint::whole_triangle);
                            beyond |= value.is_none();
                            value.unwrap_or_default()
                        })
                        .collect();
                    part.mesh.triangle_paint.push(mitcad_3mf::TrianglePaint {
                        attribute: attribute.to_owned(),
                        values,
                    });
                }
                if beyond {
                    exported
                        .warnings
                        .push(crate::print_files::PAINTED_BEYOND_STATES.to_owned());
                }
            }
            exported.paint_slots = written.paint_slots;
            exported.slots = written.slots;
            exported.printed = settings
                .iter()
                .map(|s| s.material.clone())
                .zip(written.own_values)
                .collect();
            exported.warnings.extend(written.warnings);
            exported.keyed_warnings.extend(written.keyed_warnings);
            // 100 % infill in a pattern that does not work at it
            // (mitcad#7719), the bodies' own and their zones'.
            let full_infill = self.exported_full_infill(dialect, &settings, &exported);
            exported.warnings.extend(full_infill);
        }
        // The bodies' Infill Zones (mitcad#6068): the slicer's modifier
        // volumes, after the paintings, whose values are the parts' own
        // triangles'.
        let zones = self.zone_volumes(&exported, model.unit);
        if !zones.is_empty() {
            match dialect {
                Some(dialect) => crate::print_files::infill_zones::write_zones(
                    dialect,
                    &mut model,
                    &exported.slots,
                    zones,
                ),
                None => exported
                    .warnings
                    .push(crate::print_files::infill_zones::PLAIN.to_owned()),
            }
        }
        let data = mitcad_3mf::write(&model).map_err(|e| invalid(e.to_string()))?;
        std::fs::write(path, data).map_err(|e| invalid(format!("cannot write {path}: {e}")))?;
        Ok(exported)
    }

    /// The Infill Zones of a 3MF model's parts (mitcad#6068), in the
    /// parts' coordinates and the file's `unit`.
    fn zone_volumes(
        &self,
        exported: &Exported,
        unit: mitcad_3mf::Unit,
    ) -> Vec<crate::print_files::infill_zones::ZoneVolume> {
        let scale = match unit {
            mitcad_3mf::Unit::Micron => 1000.0,
            mitcad_3mf::Unit::Millimeter => 1.0,
            mitcad_3mf::Unit::Centimeter => 1.0 / 10.0,
            mitcad_3mf::Unit::Inch => 1.0 / 25.4,
            mitcad_3mf::Unit::Foot => 1.0 / 304.8,
            mitcad_3mf::Unit::Meter => 1.0 / 1000.0,
        };
        let volume = |part: usize, density: f64, vertices: &[[f64; 3]], triangles: &[[u32; 3]]| {
            crate::print_files::infill_zones::ZoneVolume {
                part,
                density,
                mesh: mitcad_3mf::Mesh {
                    vertices: vertices.iter().map(|p| p.map(|v| v * scale)).collect(),
                    triangles: triangles.to_vec(),
                    ..mitcad_3mf::Mesh::default()
                },
            }
        };
        // The bodies as one part (mitcad#5564): the zones of every body in
        // it, where the design places them (`merge.rs`).
        if let Some(merged) = &exported.merged {
            return merged
                .zones
                .iter()
                .map(|(density, mesh)| volume(0, *density, &mesh.vertices, &mesh.triangles))
                .collect();
        }
        let mut volumes = Vec::new();
        for (part, (body, _)) in exported.parts.iter().enumerate() {
            let Some((_, def)) = self.infill_zones_on(*body) else {
                continue;
            };
            for zone in &def.zones {
                volumes.push(volume(part, zone.density, &zone.vertices, &zone.triangles));
            }
        }
        volumes
    }

    /// The filaments of a part's faces coloured on their own (mitcad#4348):
    /// the distinct colours of its triangles (`colors`, the 3MF mesh's)
    /// with their faces' filament materials and alphas (`prints`,
    /// mitcad#5758, mitcad#6675: by triangle; empty for none), in the order
    /// of their first use, and for each the part's `settings` in that
    /// colour: its material (the face's own when it has one, with that material's variant for the printer,
    /// its filament values and its slicers' own keys) with the face's
    /// appearance (the body's appearance of that display colour among its
    /// faces'), the colour its `filament_colour`, as a body of that
    /// material and appearance prints. Two faces of one colour in different
    /// materials, or of one kept with two alphas, are two filaments.
    fn paint_filaments(
        &self,
        body: BodyUid,
        settings: &crate::document::EffectivePrint,
        colors: &[Option<[f64; 3]>],
        prints: &[FacePrint],
    ) -> (Vec<PaintKey>, Vec<crate::document::EffectivePrint>) {
        let own = Some(settings.material.as_str());
        let mut keys: Vec<PaintKey> = Vec::new();
        for (t, color) in colors.iter().enumerate() {
            let Some(color) = color else {
                continue;
            };
            let key = paint_key(prints, t, *color, own);
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        if keys.is_empty() {
            return (keys, Vec::new());
        }
        // The faces' appearances with their colours and the materials of
        // the faces that have them (mitcad#5758: the face's material, none
        // for the body's).
        let face_material: BTreeMap<usize, String> = self
            .face_material_indices(body)
            .into_iter()
            .flat_map(|(material, faces)| faces.into_iter().map(move |f| (f, material.clone())))
            .collect();
        let mut looks: Vec<(String, PaintKey)> = Vec::new();
        for (id, faces) in self.face_appearance_indices(body) {
            let Some(look) = self.appearance(&id) else {
                continue;
            };
            let bytes = color_bytes(look.display_color());
            let alpha = look.filament_alpha();
            for face in faces {
                let key = PaintKey {
                    bytes,
                    alpha,
                    material: face_material
                        .get(&face)
                        .filter(|m| **m != settings.material)
                        .cloned(),
                };
                if !looks.iter().any(|(i, k)| *i == id && *k == key) {
                    looks.push((id.clone(), key));
                }
            }
        }
        let paints = keys
            .iter()
            .map(|key| {
                // The face's own material in place of the body's
                // (mitcad#5758): its variant, filament values and slicers'
                // own keys; the printer and process stay the part's.
                let mut paint = key
                    .material
                    .as_deref()
                    .and_then(|m| self.change_filament_print(settings, m, None))
                    .unwrap_or_else(|| settings.clone());
                paint.appearance = looks
                    .iter()
                    .find(|(_, k)| k == key)
                    .or_else(|| {
                        looks
                            .iter()
                            .find(|(_, k)| k.bytes == key.bytes && k.alpha == key.alpha)
                    })
                    .or_else(|| looks.iter().find(|(_, k)| k.bytes == key.bytes))
                    .map(|(id, _)| id.clone());
                let [r, g, b] = key.bytes;
                let alpha = key.alpha.map(|a| format!("{a:02X}")).unwrap_or_default();
                let from = paint
                    .filament
                    .get("filament_colour")
                    .map(|(_, from)| from.clone())
                    .unwrap_or(crate::document::PrintFrom::Material(paint.material.clone()));
                paint.filament.insert(
                    "filament_colour".to_owned(),
                    (
                        serde_json::json!(format!("#{r:02X}{g:02X}{b:02X}{alpha}")),
                        from,
                    ),
                );
                paint
            })
            .collect();
        (keys, paints)
    }

    /// A body's colour in a STEP, IGES or OBJ file without one given
    /// (mitcad#3677), its look as the view shows it: its appearance's
    /// display colour (its own, else that of the body it was made from,
    /// else the one chosen with its component's default material,
    /// [`Document::shown_appearance`]), else the colour its import gave it,
    /// else the look of a body without an appearance ([`Appearance::default`]), so that no body is written
    /// without a colour and left to the reading program's default.
    ///
    /// [`Appearance::default`]: crate::appearance::Appearance::default
    pub fn export_look_color(&self, body: BodyUid) -> [f64; 3] {
        self.shown_appearance(body)
            .and_then(|id| self.appearance(id))
            .map(|a| a.display_color())
            .or_else(|| self.imported_color(body))
            .unwrap_or_else(|| crate::appearance::Appearance::default().display_color())
    }

    /// The colour a base feature gave a new body.
    #[doc(hidden)]
    pub fn imported_color(&self, body: BodyUid) -> Option<[f64; 3]> {
        match &self.feature(body.feature)?.def {
            FeatureDef::Base(base) if base.operation == Operation::NewBody => {
                base.body_numbered(body.index)?.color
            }
            _ => None,
        }
    }

    /// Writes the geometry of an evaluated sketch to a DXF file, in sketch
    /// coordinates and in `unit` (mitcad#1408: the design's unless the
    /// export names another). Construction curves and center lines are
    /// written, on the layer `construction`, only with `construction`
    /// (mitcad#1445). With `points`, the sketch's free-standing points are
    /// written as POINT entities on the layer `POINTS` (mitcad#1963: hole
    /// marks for a cutting table), its construction points on the layer
    /// `construction` only with `construction` too. Its texts and QR codes
    /// are written as their outlines (mitcad#2163): each piece a LINE or a
    /// SPLINE of degree 2 or 3 on the layer `0`. Returns the number of
    /// entities.
    pub fn export_sketch_dxf(
        &self,
        sketch: FeatureUid,
        path: &str,
        unit: crate::expr::LengthUnit,
        construction: bool,
        points: bool,
        options: &mitcad_dxf::WriteOptions,
    ) -> Result<usize, ModelError> {
        let entry = self
            .feature(sketch)
            .ok_or(ModelError::NoSuchFeature(sketch))?;
        if !matches!(entry.def, FeatureDef::Sketch(_)) {
            return Err(invalid(format!(
                "{} ({sketch}) is not a sketch",
                entry.name
            )));
        }
        if !self.status(sketch).is_some_and(|s| s.is_ok()) {
            return Err(invalid(format!(
                "{} has no result to export (it failed, is suppressed or is after the marker)",
                entry.name
            )));
        }
        let FeatureDef::Sketch(def) = &entry.def else {
            unreachable!("checked above");
        };
        let output = self
            .sketch_output(sketch)
            .ok_or_else(|| invalid(format!("{} has no result to export", entry.name)))?;
        // Every curve of the sketch once, in its solved geometry; the lines
        // that stand for the sketch's axes (mitcad#500) are not drawn.
        // Construction curves and center lines, which are not cut, only
        // when asked for, on their own layer (mitcad#1445). The same curves
        // as the IGES export's (mitcad#3540, `sketch_iges`).
        let curves: Vec<(&str, String, SegmentGeometry)> =
            sketch_iges::export_curves(def, output, construction)
                .into_iter()
                .map(|c| {
                    let layer = if c.helper { "construction" } else { "0" };
                    (layer, c.name, c.curve.whole())
                })
                .collect();
        // Texts and QR codes as their outlines (mitcad#2163): each piece a
        // line or a spline on the layer 0, as Explode Text makes them.
        let mut curves = curves;
        for outline in output.texts.iter() {
            for (name, piece) in crate::sketch::text_explode::outline_pieces(outline) {
                curves.push(("0", name, piece.geometry()));
            }
        }
        let mut drawing = sketch_drawing(curves.iter().map(|(l, n, g)| (*l, n.as_str(), g)))
            .map_err(|e| invalid(format!("{}: {e}", entry.name)))?;
        if points {
            for (layer, at) in sketch_free_points(def, &output.solved.points, construction) {
                drawing.push(
                    layer,
                    mitcad_dxf::Geometry::Point(mitcad_dxf::Point2::new(at[0], at[1])),
                );
            }
        }
        let drawing = dxf_in_unit(drawing, unit);
        mitcad_dxf::write_file(&drawing, path, options)
            .map_err(|e| invalid(format!("cannot write {path}: {e}")))?;
        Ok(drawing.entities.len())
    }
}

// --- The unit of a DXF export (mitcad#1408) ----------------------------------

/// The DXF drawing unit (`$INSUNITS`) of a length unit: every unit a
/// design can be in has one.
pub fn dxf_units(unit: crate::expr::LengthUnit) -> mitcad_dxf::Units {
    use crate::expr::LengthUnit;
    use mitcad_dxf::Units;
    match unit {
        LengthUnit::Micrometre => Units::Microns,
        LengthUnit::Millimetre => Units::Millimeters,
        LengthUnit::Centimetre => Units::Centimeters,
        LengthUnit::Metre => Units::Meters,
        LengthUnit::Kilometre => Units::Kilometers,
        LengthUnit::Inch => Units::Inches,
        LengthUnit::Foot => Units::Feet,
        LengthUnit::Yard => Units::Yards,
        LengthUnit::Mile => Units::Miles,
        LengthUnit::Mil => Units::Mils,
    }
}

/// A drawing made in millimetres, written in `unit` instead: every
/// coordinate, radius and text height divided by the unit's length in
/// millimetres, and the drawing's `$INSUNITS` (and so `$MEASUREMENT`) the
/// unit's. A millimetre drawing stays as it is.
pub fn dxf_in_unit(
    drawing: mitcad_dxf::Drawing,
    unit: crate::expr::LengthUnit,
) -> mitcad_dxf::Drawing {
    let millimetres = unit.millimetres();
    let mut drawing = if millimetres == 1.0 {
        drawing
    } else {
        let scale = 1.0 / millimetres;
        drawing.transformed(&mitcad_dxf::Affine::scale(scale, scale))
    };
    drawing.units = dxf_units(unit);
    drawing
}

/// The `units` of a DXF export: the unit it names (`mm`, `in`, … as
/// `set_units` reads them), or `default` (the design's) when it names none.
pub fn dxf_export_unit(
    units: Option<&str>,
    default: crate::expr::LengthUnit,
) -> Result<crate::expr::LengthUnit, String> {
    match units {
        None => Ok(default),
        Some(text) => crate::file::parse_length_unit(text.trim()),
    }
}

/// The DXF drawing of a sketch's solved curves: each curve (its layer,
/// its name for messages and its geometry) once, in sketch coordinates and
/// millimetres.
///
/// This is the one place that maps sketch geometry to DXF.
#[doc(hidden)]
pub fn sketch_drawing<'a>(
    curves: impl IntoIterator<Item = (&'a str, &'a str, &'a SegmentGeometry)>,
) -> Result<mitcad_dxf::Drawing, String> {
    use mitcad_dxf::{Drawing, Geometry, Point2, Spline, Units};

    let point = |p: [f64; 2]| Point2::new(p[0], p[1]);
    let mut drawing = Drawing::new(Units::Millimeters);
    {
        for (layer, name, segment_geometry) in curves {
            let geometry = match segment_geometry {
                SegmentGeometry::Line { start, end } => Geometry::Line {
                    start: point(*start),
                    end: point(*end),
                },
                SegmentGeometry::Arc {
                    center,
                    radius,
                    start_angle,
                    end_angle,
                } => Geometry::arc(point(*center), *radius, *start_angle, *end_angle),
                SegmentGeometry::Circle { center, radius, .. } => Geometry::Circle {
                    center: point(*center),
                    radius: *radius,
                },
                SegmentGeometry::Ellipse {
                    center,
                    major_radius,
                    minor_radius,
                    rotation,
                } => ellipse(
                    point(*center),
                    *major_radius,
                    *minor_radius,
                    *rotation,
                    None,
                ),
                SegmentGeometry::EllipseArc {
                    center,
                    major_radius,
                    minor_radius,
                    rotation,
                    start_angle,
                    end_angle,
                } => ellipse(
                    point(*center),
                    *major_radius,
                    *minor_radius,
                    *rotation,
                    Some((*start_angle, *end_angle)),
                ),
                SegmentGeometry::BSpline {
                    degree,
                    poles,
                    weights,
                    knots,
                    multiplicities,
                    periodic,
                } => {
                    if *periodic {
                        return Err(format!(
                            "{name}: periodic splines cannot be written to DXF yet"
                        ));
                    }
                    Geometry::Spline(Spline {
                        degree: *degree,
                        control_points: poles.iter().map(|p| point(*p)).collect(),
                        knots: knots
                            .iter()
                            .zip(multiplicities)
                            .flat_map(|(k, m)| std::iter::repeat_n(*k, *m as usize))
                            .collect(),
                        weights: weights.clone(),
                        ..Spline::default()
                    })
                }
            };
            drawing.push(layer, geometry);
        }
    }
    Ok(drawing)
}

/// The sketch's free-standing points (mitcad#1963), each with its DXF
/// layer and its solved place in sketch coordinates and millimetres: the
/// points no curve refers to (not an end, centre or control point), on the
/// layer `POINTS`; the construction ones on the layer `construction`, only
/// with `construction`. The sketch's origin point and its axes' ends, which
/// stand for the sketch's own frame, are not among them.
pub(crate) fn sketch_free_points(
    def: &crate::features::SketchDef,
    solved: &BTreeMap<crate::ids::EntityUid, [f64; 2]>,
    construction: bool,
) -> Vec<(&'static str, [f64; 2])> {
    let used: BTreeSet<crate::ids::EntityUid> =
        def.entities.iter().flat_map(|e| e.kind.points()).collect();
    let origin = crate::sketch::axes::origin_point(def);
    def.entities
        .iter()
        .filter(|e| e.kind.is_point() && e.axis.is_none())
        .filter(|e| !used.contains(&e.id) && Some(e.id) != origin)
        .filter(|e| construction || !e.construction)
        .filter_map(|e| {
            let at = match e.kind {
                crate::sketch::EntityKind::Point { at } => solved.get(&e.id).copied().unwrap_or(at),
                _ => return None,
            };
            let layer = if e.construction {
                "construction"
            } else {
                "POINTS"
            };
            Some((layer, at))
        })
        .collect()
}

/// An ellipse, or the arc between two parameter angles counter-clockwise,
/// with the first axis `rotation` from the x axis. DXF needs the major axis
/// to be the longer one, so a longer second axis turns the frame a quarter
/// and the parameters back by as much.
fn ellipse(
    center: mitcad_dxf::Point2,
    first: f64,
    second: f64,
    rotation: f64,
    arc: Option<(f64, f64)>,
) -> mitcad_dxf::Geometry {
    use std::f64::consts::{FRAC_PI_2, TAU};
    let turn = if second > first { FRAC_PI_2 } else { 0.0 };
    let (major, minor) = (first.max(second), first.min(second));
    let (start_param, end_param) = match arc {
        None => (0.0, TAU),
        Some((start, end)) => {
            let span = if end <= start {
                end + TAU - start
            } else {
                end - start
            };
            let start = (start - turn).rem_euclid(TAU);
            (start, start + span)
        }
    };
    mitcad_dxf::Geometry::Ellipse {
        center,
        major_axis: mitcad_dxf::Point2::polar(rotation + turn) * major,
        ratio: minor / major,
        start_param,
        end_param,
    }
}
