// SPDX-License-Identifier: MIT
//! The 3D annotations of STEP AP242 files (mitcad#7236) as the model hands
//! them to the kernel and gets them back: a dimension's value and
//! tolerance, a datum's letter, a feature control frame, a note's words,
//! each about faces and edges by their index in the kernel's order, with
//! the picture a viewer draws that shows no data.
//!
//! Lengths are millimetres and angles radians, tolerances too. Nothing here
//! knows a file's unit: the kernel converts.

use crate::exchange::FileRead;

/// What an annotation in a file is. Every length between two picks is a
/// distance there; [`FileAnnotation::measure`] says which.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileAnnotationKind {
    Distance,
    Angle,
    Radius,
    Diameter,
    Note,
    Datum,
    Frame,
}

/// A body of a part or a definition, or one of its faces, edges or
/// vertices, by its index in the kernel's order
/// ([`crate::kernel::Kernel::faces`], [`crate::kernel::Kernel::edges`],
/// [`crate::kernel::Kernel::vertex_positions`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilePick {
    Body { body: usize },
    Face { body: usize, face: usize },
    Edge { body: usize, edge: usize },
    Vertex { body: usize, vertex: usize },
}

impl FilePick {
    pub fn body(self) -> usize {
        match self {
            Self::Body { body }
            | Self::Face { body, .. }
            | Self::Edge { body, .. }
            | Self::Vertex { body, .. } => body,
        }
    }
}

/// How a dimension's value may vary: millimetres or radians, `lower` with
/// its sign.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum FileTolerance {
    #[default]
    None,
    Deviations {
        upper: f64,
        lower: f64,
    },
    Limits {
        upper: f64,
        lower: f64,
    },
    /// An ISO 286 class: `hole` with `H` and `7`, with its deviations
    /// (upper, lower) where they are known.
    Fit {
        hole: bool,
        variance: String,
        grade: String,
        deviations: Option<(f64, f64)>,
    },
}

/// A material condition, of a tolerance or of a datum it refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileCondition {
    Maximum,
    Least,
}

/// A feature control frame: the characteristic by the model's key
/// (`flatness`), the zone's width (mm; `diameter` for Ø), its material
/// condition and the datums in their order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FileFrame {
    pub characteristic: String,
    pub value: f64,
    pub diameter: bool,
    pub condition: Option<FileCondition>,
    pub datums: Vec<(String, Option<FileCondition>)>,
}

/// An annotation's picture in its part's coordinates (mm): its plane and
/// its lines, the texts' strokes among them.
#[derive(Debug, Clone, PartialEq)]
pub struct FilePicture {
    pub origin: [f64; 3],
    pub normal: [f64; 3],
    pub x: [f64; 3],
    pub lines: Vec<Vec<[f64; 3]>>,
}

impl Default for FilePicture {
    fn default() -> Self {
        Self {
            origin: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
            x: [1.0, 0.0, 0.0],
            lines: Vec::new(),
        }
    }
}

/// An annotation of a STEP file.
#[derive(Debug, Clone, PartialEq)]
pub struct FileAnnotation {
    pub kind: FileAnnotationKind,
    /// Its name; empty when the file gives none.
    pub name: String,
    pub a: Vec<FilePick>,
    /// The second pick of a distance or an angle; without one it is a size
    /// of the first (a hole's `depth`), named by [`FileAnnotation::measure`].
    pub b: Vec<FilePick>,
    /// A dimension's value: millimetres, or radians for an angle.
    pub value: f64,
    /// False where the file gives a dimension its two sizes and no value
    /// of its own: `value` is then only what the tolerance counts from.
    pub nominal: bool,
    pub decimals: Option<u8>,
    /// Which measure a distance is (`offset`, `axis_distance`), or what the
    /// file calls it; empty when it does not say.
    pub measure: String,
    pub tolerance: FileTolerance,
    /// A note's words; a dimension's own words after its value.
    pub text: String,
    /// A dimension's own words before its value, and in its place.
    pub before: String,
    pub replace: String,
    /// A datum's letter.
    pub letter: String,
    pub frame: Option<FileFrame>,
    /// The dimension a frame stands under, by its index in the same list.
    pub on: Option<usize>,
    pub picture: FilePicture,
}

impl FileAnnotation {
    pub fn new(kind: FileAnnotationKind, name: &str) -> Self {
        Self {
            kind,
            name: name.to_owned(),
            a: Vec::new(),
            b: Vec::new(),
            value: 0.0,
            nominal: true,
            decimals: None,
            measure: String::new(),
            tolerance: FileTolerance::None,
            text: String::new(),
            before: String::new(),
            replace: String::new(),
            letter: String::new(),
            frame: None,
            on: None,
            picture: FilePicture::default(),
        }
    }
}

/// A named view and the annotations of the design's own definition it
/// shows, by their index there.
#[derive(Debug, Clone, PartialEq)]
pub struct FileView {
    pub name: String,
    pub eye: [f64; 3],
    pub target: [f64; 3],
    pub up: [f64; 3],
    /// The height it shows, mm.
    pub height: f64,
    pub annotations: Vec<usize>,
}

/// Why an annotation did not become data of the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnwrittenReason {
    /// A face or an edge it is about has no entity in the file.
    PickNotWritten,
    /// Its picks are in different parts of the file.
    SeveralParts,
    /// Its frame refers to a datum its part has no label for.
    DatumMissing,
    /// AP242 has no entity for its kind.
    KindUnknown,
}

/// An annotation that did not become data: which one, why, and whether its
/// picture is in the file all the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unwritten {
    pub definition: usize,
    pub annotation: usize,
    pub reason: UnwrittenReason,
    pub picture: bool,
}

/// What [`crate::kernel::Kernel::read_annotated_file`] read: the file as
/// [`crate::kernel::Kernel::read_file_structure`] gives it, and its
/// annotations.
#[derive(Debug, Clone)]
pub struct AnnotatedFile<S> {
    pub read: FileRead<S>,
    /// Each with the part it is on (an index of
    /// [`crate::exchange::ImportAssembly::parts`]; 0 for a file read as
    /// bodies), in the parts' order. [`FileAnnotation::on`] counts among
    /// those of the same part.
    pub annotations: Vec<(usize, FileAnnotation)>,
    /// Pictures without data, not read.
    pub pictures_only: usize,
    /// Annotations that could not be read, in words.
    pub left_out: Vec<String>,
}

impl<S> AnnotatedFile<S> {
    /// A file read without annotations.
    pub fn bare(read: FileRead<S>) -> Self {
        Self {
            read,
            annotations: Vec::new(),
            pictures_only: 0,
            left_out: Vec::new(),
        }
    }
}
