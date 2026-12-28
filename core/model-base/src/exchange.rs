// SPDX-License-Identifier: MIT
//! The data of data exchange that the geometry kernel reads and writes:
//! bodies read from files, bodies to write with their placements, file
//! formats and their options, and triangle meshes (mitcad#777: below the
//! model, next to the [`Kernel`] trait).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[cfg(doc)]
use crate::kernel::Kernel;
use crate::transform::Transform;

/// What a body is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyKind {
    /// One or more closed solids.
    Solid,
    /// Faces or open shells with surfaces (a surface body).
    Sheet,
    /// Triangles without surfaces (from STL or OBJ).
    Mesh,
    Empty,
}

impl BodyKind {
    /// `solid`, `sheet`, `mesh` or `empty`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Sheet => "sheet",
            Self::Mesh => "mesh",
            Self::Empty => "empty",
        }
    }
}

/// A body read from a file or built by an importer.
#[derive(Debug, Clone)]
pub struct ImportBody<S> {
    pub name: Option<String>,
    /// sRGB components in [0, 1].
    pub color: Option<[f64; 3]>,
    pub shape: S,
    /// The faces coloured otherwise than the body (mitcad#2313: a STEP or
    /// IGES file's faces with colours of their own); the import gives them
    /// face appearances. Empty for most importers.
    pub face_colors: Vec<FaceColor>,
}

/// A face of a body and its colour (mitcad#2313): the face's index in the
/// body's shape, from 0 in the kernel's face order (the order of
/// [`Kernel::faces`]; face `i` of an imported body is
/// `<feature>:import(<first_face + i>)`), and sRGB components in [0, 1].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FaceColor {
    pub face: usize,
    pub color: [f64; 3],
}

/// What [`Kernel::read_file_structure`] read (mitcad#1274): a file's
/// assembly structure, or its bodies as [`Kernel::read_file`] reads them.
#[derive(Debug, Clone)]
pub enum FileRead<S> {
    Bodies(Vec<ImportBody<S>>),
    Assembly(ImportAssembly<S>),
}

/// The assembly structure of a file (mitcad#1274): each distinct part and
/// assembly once, and the instances that place them.
#[derive(Debug, Clone)]
pub struct ImportAssembly<S> {
    pub parts: Vec<ImportPart<S>>,
    /// The instances placed in the design.
    pub roots: Vec<ImportInstance>,
}

/// A part (bodies in its own coordinates) or an assembly (instances of
/// other parts and assemblies) of a file, with its product name.
#[derive(Debug, Clone)]
pub struct ImportPart<S> {
    pub name: Option<String>,
    pub bodies: Vec<ImportBody<S>>,
    pub instances: Vec<ImportInstance>,
}

/// An instance of [`ImportAssembly::parts`]`[part]`: a rigid placement in
/// its parent, and its name in the file.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportInstance {
    pub part: usize,
    pub name: Option<String>,
    pub transform: Transform,
}

/// Options of [`Kernel::read_file`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReadOptions {
    /// The length of one file unit in millimetres for formats without
    /// units (STL, OBJ).
    pub unit_mm: f64,
}

impl Default for ReadOptions {
    fn default() -> Self {
        Self { unit_mm: 1.0 }
    }
}

/// A body to write, with its display name and colour, and where it goes
/// (mitcad#19): once per placement, or once as it is without placements.
#[derive(Debug, Clone, Copy)]
pub struct ExportBody<'a, S> {
    pub name: &'a str,
    pub color: Option<[f64; 3]>,
    pub shape: &'a S,
    pub placements: &'a [BodyPlacement],
    /// The faces with appearances of their own, in their appearances'
    /// colours (mitcad#2313): STEP and IGES write them as the faces'
    /// colours beside the body's, OBJ as the faces' materials
    /// (mitcad#3837); the other formats leave them out.
    pub face_colors: &'a [FaceColor],
}

/// Where [`Kernel::write_file`] puts a body: a rotation and a translation
/// from its component's coordinates to the design's (an occurrence's
/// placement), and the occurrences' path that places it (`Arm:1/Pin:2`;
/// empty for the root's bodies). STEP writes a body's placements as the
/// instances of one part in an assembly, the other formats as moved
/// copies.
#[derive(Debug, Clone, PartialEq)]
pub struct BodyPlacement {
    pub transform: Transform,
    pub name: String,
}

/// File formats for bodies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    Step,
    Iges,
    Stl,
    Obj,
    /// OCCT's native B-rep text format.
    Brep,
    /// 3D Manufacturing Format for slicers (mitcad#13): one object with a
    /// part per body.
    #[serde(rename = "3mf")]
    ThreeMf,
    /// Universal Scene Description package for AR viewers and other
    /// programs (mitcad#123): the bodies as shaded meshes in the component
    /// hierarchy, with their appearances.
    Usdz,
    /// URDF robot description for ROS 2 (mitcad#2100): a package folder of
    /// links from the parts that move as one, joints from the design's
    /// joints, and a binary STL mesh per body. Written by the model.
    Urdf,
}

impl ExportFormat {
    /// The format of a file name's extension (`.step`/`.stp`, `.iges`/`.igs`,
    /// `.stl`, `.obj`, `.brep`/`.brp`, `.3mf`, `.usdz`, `.urdf`), ignoring
    /// case.
    pub fn of_path(path: &str) -> Option<Self> {
        let extension = Path::new(path).extension()?.to_str()?.to_ascii_lowercase();
        Some(match extension.as_str() {
            "step" | "stp" => Self::Step,
            "iges" | "igs" => Self::Iges,
            "stl" => Self::Stl,
            "obj" => Self::Obj,
            "brep" | "brp" => Self::Brep,
            "3mf" => Self::ThreeMf,
            "usdz" => Self::Usdz,
            "urdf" => Self::Urdf,
            _ => return None,
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Step => "step",
            Self::Iges => "iges",
            Self::Stl => "stl",
            Self::Obj => "obj",
            Self::Brep => "brep",
            Self::ThreeMf => "3mf",
            Self::Usdz => "usdz",
            Self::Urdf => "urdf",
        }
    }

    /// Formats that write triangles, which mesh bodies can go to.
    pub fn takes_meshes(self) -> bool {
        matches!(
            self,
            Self::Stl | Self::Obj | Self::Brep | Self::ThreeMf | Self::Usdz | Self::Urdf
        )
    }
}

/// A body as one triangle mesh ([`Kernel::triangle_mesh`]), millimetres.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TriangleMesh {
    pub vertices: Vec<[f64; 3]>,
    /// Indices into `vertices`, counter-clockwise seen from outside.
    pub triangles: Vec<[u32; 3]>,
}

/// A body's triangle mesh with each triangle's face
/// ([`Kernel::triangle_mesh_faces`], mitcad#2385).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FacedTriangleMesh {
    pub mesh: TriangleMesh,
    /// One per triangle of `mesh`: the index of the face it lies on, in
    /// the order [`Kernel::faces`] lists the faces.
    pub faces: Vec<u32>,
}

/// A body's faces as triangles for display ([`Kernel::face_meshes`],
/// mitcad#123), millimetres.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FaceMeshes {
    pub vertices: Vec<[f64; 3]>,
    /// A unit normal per vertex, out of the body.
    pub normals: Vec<[f64; 3]>,
    /// Counter-clockwise seen from outside, face by face.
    pub triangles: Vec<[u32; 3]>,
    /// Each face's number of triangles, in the order [`Kernel::faces`]
    /// lists the faces.
    pub face_triangles: Vec<u32>,
    /// A mesh body's texture coordinates (mitcad#1874: the UV nodes a glTF
    /// import keeps, mitcad#1862; u to the image's right, v up it): empty
    /// when no face has them, else one per vertex, zeros on faces without.
    pub uvs: Vec<[f64; 2]>,
}

/// STEP application protocol.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepSchema {
    /// AP214 (automotive design), read by nearly every program.
    #[default]
    Ap214,
    /// AP242 (managed model based 3D engineering).
    Ap242,
}

/// Length unit of a STEP, IGES, STL, OBJ or 3MF file (the mesh formats
/// since mitcad#734).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LengthUnit {
    #[default]
    #[serde(rename = "mm")]
    Millimeter,
    #[serde(rename = "cm")]
    Centimeter,
    #[serde(rename = "m")]
    Meter,
    #[serde(rename = "in")]
    Inch,
    #[serde(rename = "ft")]
    Foot,
}

impl LengthUnit {
    /// The length of one unit in millimetres.
    pub fn millimeters(self) -> f64 {
        match self {
            Self::Millimeter => 1.0,
            Self::Centimeter => 10.0,
            Self::Meter => 1000.0,
            Self::Inch => 25.4,
            Self::Foot => 304.8,
        }
    }
}

/// Mesh refinement of STL and OBJ export: a preset or the
/// tolerances themselves.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Refinement {
    Preset(RefinementPreset),
    Custom(MeshTolerance),
}

/// Read by hand and not as an untagged enum, whose one error for every
/// refused value says nothing of what is wrong with it (mitcad#1732): a
/// text is a preset and an object the tolerances, each with its own error.
impl<'de> Deserialize<'de> for Refinement {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;

        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = Refinement;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str(
                    "a refinement: a preset (low, medium, high) or an object with deviation, \
                     angle or both",
                )
            }

            fn visit_str<E: serde::de::Error>(self, preset: &str) -> Result<Refinement, E> {
                RefinementPreset::deserialize(serde::de::value::StrDeserializer::new(preset))
                    .map(Refinement::Preset)
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                map: A,
            ) -> Result<Refinement, A::Error> {
                MeshTolerance::deserialize(serde::de::value::MapAccessDeserializer::new(map))
                    .map(Refinement::Custom)
            }
        }

        deserializer.deserialize_any(Visitor)
    }
}

impl Default for Refinement {
    fn default() -> Self {
        Self::Preset(RefinementPreset::Medium)
    }
}

/// The presets bound each doubly curved face's triangles (mitcad#398): a
/// face that would get more at the preset's deviation, which only faces
/// larger than about 15 cm can, meshes with a larger deviation that
/// grows with its size, so that a dome of metres exports in about the
/// triangles of one of centimetres.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RefinementPreset {
    /// 0.1 mm surface deviation, 30 degrees between facet normals, about
    /// 5 000 triangles a face at most.
    Low,
    /// 0.03 mm, 15 degrees, 20 000 triangles.
    Medium,
    /// 0.01 mm, 8 degrees, 50 000 triangles.
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "MeshToleranceFields")]
pub struct MeshTolerance {
    /// Largest distance between the mesh and the surface, millimetres.
    pub deviation: f64,
    /// Largest angle between neighbouring facet normals, radians.
    pub angle: f64,
    /// About how many triangles a doubly curved face gets at most; such a
    /// face that would get more meshes with a larger deviation (mitcad#398,
    /// `geometry/io` `MeshOptions::face_triangles`). 0 (the default of a
    /// tolerance given as numbers): `deviation` everywhere.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub face_triangles: u64,
    /// The longest edge a triangle of an exported mesh may have, mm
    /// (mitcad#734): STL, OBJ and 3MF split longer edges at their middles
    /// after the kernel's meshing (`edges.rs`), which keeps the mesh's shape
    /// and adds triangles only. 0 (the default, and the presets'): no limit.
    /// The kernel's meshing does not use it.
    #[serde(default, skip_serializing_if = "is_no_length")]
    pub max_edge: f64,
}

/// [`MeshTolerance`] as it is written: `deviation` or `angle` may be left
/// out, and the one left out is the Medium preset's (mitcad#1732: 0.03 mm,
/// 15 degrees); an object with neither is refused.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MeshToleranceFields {
    deviation: Option<f64>,
    angle: Option<f64>,
    #[serde(default)]
    face_triangles: u64,
    #[serde(default)]
    max_edge: f64,
}

impl TryFrom<MeshToleranceFields> for MeshTolerance {
    type Error = &'static str;

    fn try_from(fields: MeshToleranceFields) -> Result<Self, Self::Error> {
        if fields.deviation.is_none() && fields.angle.is_none() {
            return Err(
                "a refinement object needs deviation (mm), angle (radians) or both; the one \
                 left out is the medium preset's (0.03 mm, 15 degrees)",
            );
        }
        let medium = Refinement::Preset(RefinementPreset::Medium).tolerance();
        Ok(Self {
            deviation: fields.deviation.unwrap_or(medium.deviation),
            angle: fields.angle.unwrap_or(medium.angle),
            face_triangles: fields.face_triangles,
            max_edge: fields.max_edge,
        })
    }
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

fn is_no_length(length: &f64) -> bool {
    *length == 0.0
}

impl Refinement {
    /// The tolerances: (surface deviation in mm, normal angle in radians,
    /// triangles a face at most).
    pub fn tolerance(self) -> MeshTolerance {
        let (deviation, degrees, face_triangles) = match self {
            Self::Custom(tolerance) => return tolerance,
            Self::Preset(RefinementPreset::Low) => (0.1, 30.0_f64, 5_000),
            Self::Preset(RefinementPreset::Medium) => (0.03, 15.0, 20_000),
            Self::Preset(RefinementPreset::High) => (0.01, 8.0, 50_000),
        };
        MeshTolerance {
            deviation,
            angle: degrees.to_radians(),
            face_triangles,
            max_edge: 0.0,
        }
    }
}

/// Options of [`Kernel::write_file`]; each format uses its own.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportOptions {
    pub format: ExportFormat,
    pub step_schema: StepSchema,
    /// STEP, IGES, STL, OBJ and 3MF (the kernel's OBJ writer scales to it).
    pub unit: LengthUnit,
    /// STL, OBJ, 3MF and USDZ.
    pub refinement: Refinement,
    /// STL: text instead of binary.
    pub ascii: bool,
    /// USDZ: the design file's folder, which relative texture paths are
    /// relative to.
    pub design_folder: Option<PathBuf>,
    /// 3MF: the slicer whose settings go with the bodies (mitcad#640):
    /// each body's effective printer, process and filament in its dialect.
    pub dialect: Option<crate::print_keys::Dialect>,
}

impl ExportOptions {
    pub fn new(format: ExportFormat) -> Self {
        Self {
            format,
            step_schema: StepSchema::default(),
            unit: LengthUnit::default(),
            refinement: Refinement::default(),
            ascii: false,
            design_folder: None,
            dialect: None,
        }
    }
}

/// A design's component tree for a STEP export (mitcad#1915,
/// [`Kernel::write_step_tree`]): each distinct component once, as a
/// definition with its bodies and the instances of the definitions it
/// places, so that the file keeps the components and writes a component
/// placed several times once.
#[derive(Debug, Clone)]
pub struct ExportTree<'a, S> {
    /// The definitions; `definitions[0]` is the design itself (the file's
    /// top assembly, named after the file), which nothing places.
    pub definitions: Vec<ExportDefinition<'a, S>>,
    /// Named views with the annotations of the design's own definition
    /// they show (mitcad#7236).
    pub views: Vec<crate::step_annotations::FileView>,
}

/// A component in an [`ExportTree`]: its name, its bodies in its own
/// coordinates and the instances it places. Two occurrences of a component
/// share a definition when they place the same bodies and the same
/// instances at the same placements.
#[derive(Debug, Clone)]
pub struct ExportDefinition<'a, S> {
    /// The component's name (empty for the design).
    pub name: String,
    /// Its bodies, each once per placement in the definition
    /// ([`ExportBody::placements`]: the design's frame for the design's
    /// own bodies, mitcad#1775) or once as it is without placements.
    pub bodies: Vec<ExportBody<'a, S>>,
    pub instances: Vec<ExportInstance>,
    /// Its one body, named, is a part of its own named after the body,
    /// placed in the component's, rather than the component's part taking
    /// the component's name (mitcad#3441): a Reference Geometry body alone
    /// in a component keeps its name. False for the design and for every
    /// other component, whose structure stays as it was.
    pub body_product: bool,
    /// The annotations about its bodies (mitcad#7236; a pick's body is an
    /// index of `bodies`), their pictures in the bodies' coordinates.
    pub annotations: Vec<crate::step_annotations::FileAnnotation>,
}

/// An instance of [`ExportTree::definitions`]`[definition]` in its parent
/// definition: an occurrence's placement in its parent component (a
/// rotation and a translation, millimetres) and the occurrence's name
/// (`Pin:2`).
#[derive(Debug, Clone, PartialEq)]
pub struct ExportInstance {
    pub definition: usize,
    pub transform: Transform,
    pub name: String,
}
