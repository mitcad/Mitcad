// SPDX-License-Identifier: MIT
//! 3D annotations in STEP AP242 files (mitcad#7236).
//!
//! - Export: the API lays the design's annotations out and gives each as
//!   the file has it ([`ExportAnnotation`]), its picks still the design's.
//!   Here each goes to the definition of the occurrence its picks are at,
//!   its picks by the bodies', faces', edges' and vertices' indexes there
//!   and its picture in that component's coordinates (`Placed`). An
//!   occurrence with annotations of its own is a definition of its own
//!   (`step_tree`), so that they stand at its place alone. One about a
//!   body or an occurrence that is not written is left out and counted.
//! - Import: the file's annotations by part ([`FileAnnotations`]) with
//!   picks on the bodies the import made ([`ImportedAnnotation`]); the API
//!   makes them annotations of the design, which needs what they measure.

use std::collections::BTreeMap;

use crate::document::{Document, MeasurePick};
use crate::features::OccurrencePath;
use crate::ids::{BodyUid, ComponentUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::step_annotations::{FileAnnotation, FilePick, FilePicture, FileView, Unwritten};
use crate::topo::{EdgeName, FaceName, VertexName};
use crate::transform::Transform;

/// An annotation to write: what the file has of it, without its picks and
/// with its picture in the design's coordinates, and what it is about.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportAnnotation {
    /// The annotation of the design it is, or is a part of: a hole
    /// callout is several in the file.
    pub source: String,
    /// [`FileAnnotation::on`] is an index of the list this one is in.
    pub file: FileAnnotation,
    pub a: MeasurePick,
    pub b: Option<MeasurePick>,
}

/// Why an annotation given to an export is not in the file as data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AnnotationGap {
    /// About a body or an occurrence that is not written.
    NotExported,
    /// About a plane, an axis or a sketch, which the file does not have.
    Construction,
    /// Between bodies of two components.
    TwoComponents,
    /// A face or an edge it is about has no entity in the file.
    PickNotWritten,
    /// Its frame refers to a datum that its part has no label for.
    DatumMissing,
    /// The file format has no entity for its kind.
    KindUnknown,
}

/// What became of the annotations given to an export.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AnnotationsWritten {
    /// Those written as data: the design's annotations, by name, in order.
    pub written: Vec<String>,
    /// Those that are not data in the file (or not whole), why, and whether
    /// their picture is in it.
    pub gaps: Vec<(String, AnnotationGap, bool)>,
}

impl AnnotationsWritten {
    fn gap(&mut self, source: &str, why: AnnotationGap, picture: bool) {
        match self.gaps.iter_mut().find(|(name, ..)| name == source) {
            Some(known) => known.2 |= picture,
            None => self.gaps.push((source.to_owned(), why, picture)),
        }
    }
}

/// An annotation where the file has it.
pub(super) struct Placed {
    /// Its index in the list given.
    pub index: usize,
    /// The occurrences whose component it is in; empty for the design.
    pub path: Vec<OccurrenceUid>,
    /// Its picks' bodies are indexes of the bodies written, its picture is
    /// in the component's coordinates.
    pub file: FileAnnotation,
    /// Why it cannot be data, known before the file is written.
    pub gap: Option<AnnotationGap>,
}

/// Annotations of a file as [`Kernel::read_annotated_file`] gives them,
/// with the parts they are on.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FileAnnotations {
    /// Each with its part ([`crate::step_annotations::AnnotatedFile`]).
    pub annotations: Vec<(usize, FileAnnotation)>,
    pub pictures_only: usize,
    pub left_out: Vec<String>,
}

/// An annotation of an imported file and what it is about in the design:
/// the picks of its two sides, in the file's order. Empty where the body
/// it is on did not come in.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportedAnnotation {
    pub part: usize,
    pub file: FileAnnotation,
    pub a: Vec<MeasurePick>,
    pub b: Vec<MeasurePick>,
}

/// The annotations of an imported file ([`Document::import_file_annotated`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ImportedAnnotations {
    /// In the file's order; [`FileAnnotation::on`] counts among those of
    /// the same part.
    pub annotations: Vec<ImportedAnnotation>,
    pub pictures_only: usize,
    pub left_out: Vec<String>,
}

/// The names of a body's faces, edges and vertices in the kernel's order,
/// each list asked for once.
#[derive(Default)]
struct BodyNames {
    faces: Option<Vec<Vec<String>>>,
    edges: Option<Vec<Option<String>>>,
    vertices: Option<Vec<Option<String>>>,
}

impl BodyNames {
    fn faces<K: Kernel>(&mut self, kernel: &K, shape: &K::Shape) -> &[Vec<String>] {
        self.faces.get_or_insert_with(|| {
            kernel
                .faces(shape)
                .map(|faces| faces.into_iter().map(|f| f.names).collect())
                .unwrap_or_default()
        })
    }

    fn edges<K: Kernel>(&mut self, kernel: &K, shape: &K::Shape) -> &[Option<String>] {
        self.edges.get_or_insert_with(|| {
            kernel
                .edges(shape)
                .map(|edges| edges.into_iter().map(|e| e.name).collect())
                .unwrap_or_default()
        })
    }

    fn vertices<K: Kernel>(&mut self, kernel: &K, shape: &K::Shape) -> &[Option<String>] {
        self.vertices.get_or_insert_with(|| {
            kernel
                .vertex_positions(shape)
                .map(|vertices| vertices.into_iter().map(|(name, _)| name).collect())
                .unwrap_or_default()
        })
    }
}

/// Every index whose name satisfies `is`.
fn indexes<T>(names: &[T], is: impl Fn(&T) -> bool) -> Vec<usize> {
    names
        .iter()
        .enumerate()
        .filter(|(_, name)| is(name))
        .map(|(i, _)| i)
        .collect()
}

/// A picture moved by a rigid motion.
fn moved_picture(picture: &FilePicture, by: &Transform) -> FilePicture {
    FilePicture {
        origin: by.apply_point(picture.origin),
        normal: by.apply_vector(picture.normal),
        x: by.apply_vector(picture.x),
        lines: picture
            .lines
            .iter()
            .map(|line| line.iter().map(|p| by.apply_point(*p)).collect())
            .collect(),
    }
}

impl<K: Kernel> Document<K> {
    /// Where the pick's body is placed: the occurrence it names, or its
    /// component's first placement (as its values are measured there).
    fn pick_path(&self, pick: &MeasurePick) -> Vec<OccurrenceUid> {
        if let Some(path) = &pick.occurrence {
            return path.0.clone();
        }
        pick.body
            .and_then(|body| self.body_component(body))
            .filter(|component| *component != ComponentUid::ROOT)
            .and_then(|component| self.assembly().paths_to(component).into_iter().next())
            .unwrap_or_default()
    }

    /// The faces, edges or vertices a pick names, by their indexes on its
    /// body, which is `at` among the bodies written; every piece of a face
    /// named without its piece's number, as the pick means it.
    fn pick_indexes(
        &self,
        pick: &MeasurePick,
        at: usize,
        shape: &K::Shape,
        names: &mut BodyNames,
    ) -> Vec<FilePick> {
        let kernel = self.kernel();
        if let Some(face) = &pick.face {
            let own = face.to_string();
            let faces = names.faces(kernel, shape);
            let mut found = indexes(faces, |all| all.contains(&own));
            if found.is_empty() {
                found = indexes(faces, |all| {
                    all.iter().any(|name| {
                        name.parse::<FaceName>().is_ok_and(|mut name| {
                            name.split.clear();
                            name == *face
                        })
                    })
                });
            }
            return found
                .into_iter()
                .map(|face| FilePick::Face { body: at, face })
                .collect();
        }
        if let Some(edge) = &pick.edge {
            let own = edge.to_string();
            let edges = names.edges(kernel, shape);
            let mut found = indexes(edges, |name| name.as_deref() == Some(own.as_str()));
            if found.is_empty() {
                found = indexes(edges, |name| {
                    name.as_deref()
                        .and_then(|name| name.parse::<EdgeName>().ok())
                        .is_some_and(|mut name| {
                            name.index = None;
                            name == *edge
                        })
                });
            }
            return found
                .into_iter()
                .map(|edge| FilePick::Edge { body: at, edge })
                .collect();
        }
        if let Some(vertex) = &pick.vertex {
            let own = vertex.to_string();
            return indexes(names.vertices(kernel, shape), |name| {
                name.as_deref() == Some(own.as_str())
            })
            .into_iter()
            .map(|vertex| FilePick::Vertex { body: at, vertex })
            .collect();
        }
        vec![FilePick::Body { body: at }]
    }

    /// Where each annotation goes in a file of `bodies` (their shapes, in
    /// order) that the occurrence `paths` place (none for a body written
    /// once, as the design or its component has it: `by_component` then
    /// takes the pictures into the components' coordinates). Those about
    /// what is not written go to `report`.
    pub(super) fn placed_annotations(
        &self,
        annotations: &[ExportAnnotation],
        bodies: &[(BodyUid, &K::Shape)],
        paths: &[Vec<Vec<OccurrenceUid>>],
        by_component: bool,
        report: &mut AnnotationsWritten,
    ) -> Vec<Placed> {
        let mut names: BTreeMap<usize, BodyNames> = BTreeMap::new();
        let mut placed = Vec::with_capacity(annotations.len());
        for (index, annotation) in annotations.iter().enumerate() {
            // Each pick on a body: which one written, and at which path.
            let mut at = Vec::new();
            let mut missing = false;
            let mut construction = false;
            for pick in std::iter::once(&annotation.a).chain(&annotation.b) {
                let Some(uid) = pick.body else {
                    construction = true;
                    at.push(None);
                    continue;
                };
                let own = self.pick_path(pick);
                let body = bodies.iter().position(|(body, _)| *body == uid);
                match body {
                    Some(body) if by_component || paths[body].is_empty() => {
                        let written_as_is = by_component || own.is_empty();
                        missing |= !written_as_is;
                        at.push(Some((body, Vec::new(), own)));
                    }
                    Some(body) if paths[body].contains(&own) => {
                        at.push(Some((body, own.clone(), own)));
                    }
                    _ => {
                        missing = true;
                        at.push(None);
                    }
                }
            }
            if missing {
                report.gap(&annotation.source, AnnotationGap::NotExported, false);
                continue;
            }
            // Its component: its first pick's that is on a body.
            let home = at.iter().flatten().next().cloned();
            let (path, own) = home.map_or((Vec::new(), Vec::new()), |(_, path, own)| (path, own));
            let mut file = annotation.file.clone();
            let gap = if construction {
                Some(AnnotationGap::Construction)
            } else if at.iter().flatten().any(|(_, _, other)| *other != own) {
                Some(AnnotationGap::TwoComponents)
            } else {
                None
            };
            let mut sides = std::iter::once(&annotation.a)
                .chain(&annotation.b)
                .zip(&at)
                .map(|(pick, at)| match at {
                    Some((body, _, there)) if *there == own => {
                        let shape = bodies[*body].1;
                        self.pick_indexes(pick, *body, shape, names.entry(*body).or_default())
                    }
                    _ => Vec::new(),
                });
            file.a = sides.next().unwrap_or_default();
            file.b = sides.next().unwrap_or_default();
            // Without its second side it is no measure of the first alone.
            if annotation.b.is_some() && file.b.is_empty() {
                file.measure.clear();
            }
            if file.a.is_empty() && gap.is_some() {
                // Its picture hangs on the side that is there.
                file.a = std::mem::take(&mut file.b);
            }
            // The picture from the design's coordinates into the
            // component's, which the instance puts back.
            if !own.is_empty() {
                let into = crate::assembly::inverse(&self.path_transform(&own));
                file.picture = moved_picture(&file.picture, &into);
            }
            placed.push(Placed {
                index,
                path,
                file,
                gap,
            });
        }
        placed
    }

    /// The design's named views as a file has them, in the frame asked for,
    /// each showing the design's first `shown` annotations.
    pub(super) fn file_views(&self, frame: Option<Transform>, shown: usize) -> Vec<FileView> {
        let place = frame.unwrap_or(Transform::IDENTITY);
        self.named_views()
            .iter()
            .map(|view| FileView {
                name: view.name.clone(),
                eye: place.apply_point(view.eye),
                target: place.apply_point(view.target),
                up: place.apply_vector(view.up),
                height: view.height,
                annotations: (0..shown).collect(),
            })
            .collect()
    }

    /// The picks of a file's annotations on the bodies an import made:
    /// `hosts` gives, by part, each of the file's bodies' uid (none for a
    /// body left out) and the occurrence that places them first.
    pub(super) fn imported_annotations(
        &self,
        file: FileAnnotations,
        hosts: &[(Vec<Option<BodyUid>>, Option<OccurrencePath>)],
    ) -> ImportedAnnotations {
        let mut names: BTreeMap<BodyUid, BodyNames> = BTreeMap::new();
        let mut pick = |part: usize, pick: &FilePick| -> Option<MeasurePick> {
            let (bodies, occurrence) = hosts.get(part)?;
            let body = (*bodies.get(pick.body())?)?;
            let shape = self.body_shape(body)?;
            let known = names.entry(body).or_default();
            let mut out = MeasurePick {
                body: Some(body),
                occurrence: occurrence.clone(),
                ..MeasurePick::default()
            };
            match *pick {
                FilePick::Body { .. } => {}
                FilePick::Face { face, .. } => {
                    let name = known.faces(self.kernel(), shape).get(face)?.first()?;
                    out.face = Some(name.parse::<FaceName>().ok()?);
                }
                FilePick::Edge { edge, .. } => {
                    let name = known.edges(self.kernel(), shape).get(edge)?.as_ref()?;
                    out.edge = Some(name.parse::<EdgeName>().ok()?);
                }
                FilePick::Vertex { vertex, .. } => {
                    let name = known.vertices(self.kernel(), shape).get(vertex)?.as_ref()?;
                    out.vertex = Some(name.parse::<VertexName>().ok()?);
                }
            }
            Some(out)
        };
        let annotations = file
            .annotations
            .into_iter()
            .map(|(part, file)| {
                let a = file.a.iter().filter_map(|p| pick(part, p)).collect();
                let b = file.b.iter().filter_map(|p| pick(part, p)).collect();
                ImportedAnnotation { part, file, a, b }
            })
            .collect();
        ImportedAnnotations {
            annotations,
            pictures_only: file.pictures_only,
            left_out: file.left_out,
        }
    }
}

/// What a written file's report says of the annotations: `homes` has, by
/// definition, the indexes in the list given and what was known of each
/// before.
pub(super) fn report_written(
    annotations: &[ExportAnnotation],
    homes: &[Vec<(usize, Option<AnnotationGap>)>],
    unwritten: &[Unwritten],
    report: &mut AnnotationsWritten,
) {
    use crate::step_annotations::UnwrittenReason;
    for one in unwritten {
        let Some(&(index, known)) = homes
            .get(one.definition)
            .and_then(|home| home.get(one.annotation))
        else {
            continue;
        };
        let why = known.unwrap_or(match one.reason {
            UnwrittenReason::PickNotWritten => AnnotationGap::PickNotWritten,
            UnwrittenReason::SeveralParts => AnnotationGap::TwoComponents,
            UnwrittenReason::DatumMissing => AnnotationGap::DatumMissing,
            UnwrittenReason::KindUnknown => AnnotationGap::KindUnknown,
        });
        report.gap(&annotations[index].source, why, one.picture);
    }
    // What was known not to be data before the file was written is not,
    // also when the kernel does not say so: what is left of it has a
    // picture.
    for &(index, known) in homes.iter().flatten() {
        let source = &annotations[index].source;
        if let Some(why) = known
            && !report.gaps.iter().any(|(name, ..)| name == source)
        {
            report.gap(source, why, true);
        }
    }
    // In the design's order, each once, those without a gap.
    let mut sent: Vec<usize> = homes.iter().flatten().map(|(index, _)| *index).collect();
    sent.sort_unstable();
    for index in sent {
        let source = &annotations[index].source;
        if !report.written.contains(source) && !report.gaps.iter().any(|(name, ..)| name == source)
        {
            report.written.push(source.clone());
        }
    }
}
