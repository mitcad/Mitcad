// SPDX-License-Identifier: MIT
//! The assembly structure of files (mitcad#1274): a STEP file's distinct
//! parts and assemblies once each, and the instances that place them
//! (`geometry/io` `read_step_structured`), so that the import makes
//! components with occurrences instead of a body per placed copy.

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    /// A body read with the structure: its name and colour; its shape is
    /// at the same index of the shape list.
    struct StructureBody {
        name: String,
        has_color: bool,
        /// sRGB components in [0, 1].
        color: [f64; 3],
        /// The faces whose colour is not the body's (mitcad#2313).
        face_colors: Vec<StructureFaceColor>,
    }

    /// A face of a body and its colour: the face's index in the body's
    /// shape (the kernel's face order, from 0) and sRGB components in
    /// [0, 1].
    struct StructureFaceColor {
        face: usize,
        color: [f64; 3],
    }

    /// A part or an assembly of the file: a part's bodies are a run of
    /// `FileStructure::bodies`, an assembly's instances a run of
    /// `FileStructure::instances`.
    struct StructureNode {
        name: String,
        first_body: usize,
        body_count: usize,
        first_instance: usize,
        instance_count: usize,
        /// The annotations on its bodies, a run of the annotation list
        /// (mitcad#7236).
        annotation_count: usize,
    }

    /// An instance of a node: the rotation's rows and the translation
    /// (mm) in its parent, and its name in the file (may be empty).
    struct StructureInstance {
        node: usize,
        name: String,
        rotation: [f64; 9],
        translation: [f64; 3],
    }

    /// What `read_step_structure` read: with `assembly` the nodes and the
    /// instances placed in the design (`roots`), and the parts' bodies;
    /// without it the bodies alone, as `read_file` reads them.
    struct FileStructure {
        assembly: bool,
        bodies: Vec<StructureBody>,
        nodes: Vec<StructureNode>,
        instances: Vec<StructureInstance>,
        roots: Vec<StructureInstance>,
        /// Pictures without data, and the annotations not read, in words
        /// (mitcad#7236).
        pictures_only: usize,
        annotations_left_out: Vec<String>,
    }

    unsafe extern "C++" {
        include!("bridge/file_structure.hpp");
        include!("bridge/trycatch.hpp");

        type ShapeList = crate::kernel::shape::ffi::ShapeList;
        type AnnotationList = crate::kernel::step_annotations::ffi::AnnotationList;

        /// Reads a STEP file once: its structure with `keep_assembly` when
        /// it has an assembly that places two parts or more, else its
        /// bodies. The bodies' shapes are appended to the list, and with
        /// `annotated` the file's annotations to theirs, by the nodes in
        /// order (or on the bodies, without an assembly).
        fn read_step_structure(
            path: &str,
            keep_assembly: bool,
            shapes: Pin<&mut ShapeList>,
            annotated: bool,
            annotations: Pin<&mut AnnotationList>,
        ) -> Result<FileStructure>;
    }
}

use cxx::SharedPtr;
use mitcad_model::Kernel;
use mitcad_model::exchange::{
    ExportFormat, FaceColor, FileRead, ImportAssembly, ImportBody, ImportInstance, ImportPart,
    ReadOptions,
};
use mitcad_model::kernel::KernelError;
use mitcad_model::step_annotations::AnnotatedFile;
use mitcad_model::transform::Transform;

use super::shape::ffi::{Shape, new_shape_list};
use super::step_annotations;
use super::{OcctKernel, failed, shapes};

impl OcctKernel {
    /// `Kernel::read_file_structure`, with the file's 3D annotations when
    /// they are asked for (`Kernel::read_annotated_file`, mitcad#7236).
    pub(super) fn read_structure(
        &self,
        path: &str,
        options: &ReadOptions,
        keep_assembly: bool,
        annotated: bool,
    ) -> Result<AnnotatedFile<SharedPtr<Shape>>, KernelError> {
        if ExportFormat::of_path(path) != Some(ExportFormat::Step) {
            return self
                .read_file(path, options)
                .map(FileRead::Bodies)
                .map(AnnotatedFile::bare);
        }
        let mut list = new_shape_list();
        let mut found = step_annotations::ffi::new_annotation_list();
        let read = ffi::read_step_structure(
            path,
            keep_assembly,
            list.pin_mut(),
            annotated,
            found.pin_mut(),
        )
        .map_err(failed)?;
        // The annotations are listed node by node, or all on the bodies.
        let count = step_annotations::ffi::annotation_count(&found);
        let owners: Vec<usize> = if read.assembly {
            read.nodes
                .iter()
                .enumerate()
                .flat_map(|(part, node)| std::iter::repeat_n(part, node.annotation_count))
                .collect()
        } else {
            vec![0; count]
        };
        let annotations = owners
            .into_iter()
            .enumerate()
            .map(|(i, part)| {
                let annotation = step_annotations::ffi::annotation_at(&found, i).map_err(failed)?;
                Ok((part, step_annotations::from_bridge(annotation)))
            })
            .collect::<Result<Vec<_>, KernelError>>()?;
        let annotated = |structure| AnnotatedFile {
            read: structure,
            annotations,
            pictures_only: read.pictures_only,
            left_out: read.annotations_left_out,
        };
        let named = |name: String| (!name.is_empty()).then_some(name);
        let mut bodies: Vec<ImportBody<SharedPtr<Shape>>> = read
            .bodies
            .into_iter()
            .zip(shapes(&list))
            .map(|(info, shape)| ImportBody {
                name: named(info.name),
                color: info.has_color.then_some(info.color),
                shape,
                face_colors: info
                    .face_colors
                    .iter()
                    .map(|f| FaceColor {
                        face: f.face,
                        color: f.color,
                    })
                    .collect(),
            })
            .collect();
        if !read.assembly {
            return Ok(annotated(FileRead::Bodies(bodies)));
        }
        let instance = |i: &ffi::StructureInstance| ImportInstance {
            part: i.node,
            name: named(i.name.clone()),
            transform: Transform {
                linear: std::array::from_fn(|r| std::array::from_fn(|c| i.rotation[3 * r + c])),
                translation: i.translation,
            },
        };
        let mut parts = Vec::with_capacity(read.nodes.len());
        // The nodes take their bodies in order, each a run of the list.
        let mut rest = bodies.drain(..);
        for node in &read.nodes {
            parts.push(ImportPart {
                name: named(node.name.clone()),
                bodies: rest.by_ref().take(node.body_count).collect(),
                instances: read.instances
                    [node.first_instance..node.first_instance + node.instance_count]
                    .iter()
                    .map(instance)
                    .collect(),
            });
        }
        Ok(annotated(FileRead::Assembly(ImportAssembly {
            parts,
            roots: read.roots.iter().map(instance).collect(),
        })))
    }
}
