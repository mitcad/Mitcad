// SPDX-License-Identifier: MIT
//! STEP files of the design's component tree (mitcad#1915): a STEP file of
//! bodies that occurrences place keeps the design's components. Each
//! component that places a body written is a definition, written once and
//! instanced by every occurrence that places it
//! ([`Kernel::write_step_tree`]), as the import reads assemblies back
//! (`assembly_import`).
//!
//! - The tree is made from the placements the other formats write (the
//!   shown occurrences of a body's component, all of them when none is
//!   shown, within the occurrence asked for): every occurrence on their
//!   paths is an instance, placed in its parent by its own placement (as a
//!   flexed joint moves it there).
//! - Two occurrences of a component share a definition when they place the
//!   same bodies and the same instances at the same placements; otherwise
//!   (a body shown in one only, a joint flexed in one) each is a
//!   definition of its own, named after the component.
//! - The design's own bodies and its top occurrences go into the top
//!   assembly, in a coordinate system's frame when one is asked for
//!   (mitcad#1775).
//! - A file of the design's own bodies only (no occurrence places one) is a
//!   tree of the design alone (mitcad#2861): the kernel writes it as one
//!   top-level part holding the bodies directly when it can (one body, or
//!   bodies that are each one solid or one sheet, mitcad#2897, or several,
//!   mitcad#2958, under names that keep them apart), in the coordinate
//!   system's frame when one is asked for.
//! - 3D annotations (mitcad#7236, `step_annotations`) are of the definition
//!   of the occurrence they are at: an occurrence with annotations of its
//!   own is a definition of its own.
//! - Every file is written as before ([`Kernel::write_file`]) when the
//!   kernel has no component trees.

use std::collections::BTreeMap;

use super::step_annotations::{AnnotationsWritten, ExportAnnotation, Placed, report_written};
use super::{
    BodyPlacement, ExportBody, ExportDefinition, ExportInstance, ExportOptions, ExportTree,
    kernel_error,
};
use crate::document::{Document, ModelError};
use crate::ids::{ComponentUid, OccurrenceUid};
use crate::kernel::{Kernel, KernelError};
use crate::step_annotations::FilePick;
use crate::transform::Transform;

/// What one occurrence path places: the bodies written there (by index)
/// and the occurrences one level below it.
#[derive(Default)]
struct PathNode {
    bodies: Vec<usize>,
    children: Vec<OccurrenceUid>,
}

/// What makes two occurrences' contents one definition: the component, its
/// bodies, each instance's occurrence, definition and placement
/// (exactly), and the annotations at it.
type DefinitionKey = (
    ComponentUid,
    Vec<usize>,
    Vec<(OccurrenceUid, usize, [u64; 12])>,
    Vec<usize>,
);

/// The annotations a tree is written with (mitcad#7236).
pub(super) struct TreeAnnotations<'a> {
    /// The list given to the export.
    pub given: &'a [ExportAnnotation],
    /// Where each goes.
    pub placed: &'a [Placed],
    /// Whether the named views are written with them.
    pub views: bool,
    pub report: &'a mut AnnotationsWritten,
}

/// A pick by its body's place among the definition's bodies, which
/// `bodies` lists by their indexes.
fn local_pick(pick: &FilePick, bodies: &[usize]) -> Option<FilePick> {
    let body = bodies.iter().position(|b| *b == pick.body())?;
    Some(match *pick {
        FilePick::Body { .. } => FilePick::Body { body },
        FilePick::Face { face, .. } => FilePick::Face { body, face },
        FilePick::Edge { edge, .. } => FilePick::Edge { body, edge },
        FilePick::Vertex { vertex, .. } => FilePick::Vertex { body, vertex },
    })
}

/// A placement's numbers exactly, -0 as 0.
fn transform_bits(t: &Transform) -> [u64; 12] {
    let numbers = t.linear.iter().flatten().chain(&t.translation);
    let mut bits = [0; 12];
    for (bit, number) in bits.iter_mut().zip(numbers) {
        *bit = (number + 0.0).to_bits();
    }
    bits
}

impl<K: Kernel> Document<K> {
    /// Writes `bodies` to a STEP file as the design's component tree (see
    /// the module documentation), the design alone when no occurrence
    /// places a body (mitcad#2861). `paths` holds each body's occurrence
    /// paths (in `bodies` order), none or the empty path for a body
    /// written once as the design has it; `frame` maps the design's
    /// coordinates into a coordinate system's. False when no tree was
    /// written: the kernel has no component trees ([`Kernel::write_file`]
    /// writes the file then). `own_products` tells, in `bodies` order, the
    /// bodies that alone in a component are a part of their own named
    /// after them ([`ExportDefinition::body_product`], mitcad#3441).
    /// The annotations' report says what became of each.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn write_step_tree(
        &self,
        path: &str,
        bodies: &[ExportBody<'_, K::Shape>],
        own_products: &[bool],
        paths: &[Vec<Vec<OccurrenceUid>>],
        frame: Option<Transform>,
        options: &ExportOptions,
        annotations: TreeAnnotations<'_>,
    ) -> Result<bool, ModelError> {
        // What each occurrence path places.
        let mut nodes: BTreeMap<Vec<OccurrenceUid>, PathNode> = BTreeMap::new();
        nodes.insert(Vec::new(), PathNode::default());
        for (index, body_paths) in paths.iter().enumerate() {
            if body_paths.is_empty() {
                nodes.entry(Vec::new()).or_default().bodies.push(index);
            }
            for occurrences in body_paths {
                let node = nodes.entry(occurrences.clone()).or_default();
                if !node.bodies.contains(&index) {
                    node.bodies.push(index);
                }
                for (depth, &child) in occurrences.iter().enumerate() {
                    let parent = nodes.entry(occurrences[..depth].to_vec()).or_default();
                    if !parent.children.contains(&child) {
                        parent.children.push(child);
                    }
                }
            }
        }
        let assembly = self.assembly();
        let component_of = |occurrences: &[OccurrenceUid]| {
            occurrences
                .last()
                .and_then(|o| assembly.occurrence(*o))
                .map_or(ComponentUid::ROOT, |o| o.component)
        };
        // The design's own bodies in the frame asked for.
        let framed: Vec<BodyPlacement> = frame
            .map(|transform| BodyPlacement {
                transform,
                name: String::new(),
            })
            .into_iter()
            .collect();
        // Deepest first, so that the definitions a path's instances place
        // are made before its own; the design (the empty path) last, as
        // `definitions[0]`.
        let mut order: Vec<Vec<OccurrenceUid>> = nodes.keys().cloned().collect();
        order.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
        let mut definitions = vec![ExportDefinition {
            name: String::new(),
            bodies: Vec::new(),
            instances: Vec::new(),
            body_product: false,
            annotations: Vec::new(),
        }];
        // By definition: each annotation's index in the list given, and
        // what is known of it.
        let mut homes = vec![Vec::new()];
        let mut known: BTreeMap<DefinitionKey, usize> = BTreeMap::new();
        let mut of_path: BTreeMap<Vec<OccurrenceUid>, usize> = BTreeMap::new();
        for occurrences in order {
            let mut node = nodes.remove(&occurrences).unwrap_or_default();
            let component = component_of(&occurrences);
            // The instances in the order the component has its occurrences.
            node.children.sort_by_key(|c| {
                assembly
                    .children(component)
                    .position(|o| o.uid == *c)
                    .unwrap_or(usize::MAX)
            });
            node.bodies.sort_unstable();
            let design = occurrences.is_empty();
            let instances: Vec<(OccurrenceUid, usize, Transform)> = node
                .children
                .iter()
                .map(|&child| {
                    let mut below = occurrences.clone();
                    below.push(child);
                    let step = self.occurrence_step(&occurrences, child);
                    let step = match frame {
                        Some(f) if design => f.after(&step),
                        _ => step,
                    };
                    (child, of_path[&below], step)
                })
                .collect();
            let placements: &[BodyPlacement] = if design { &framed[..] } else { &framed[..0] };
            let here: Vec<&Placed> = annotations
                .placed
                .iter()
                .filter(|a| a.path == occurrences)
                .collect();
            let picks = |all: &[FilePick]| -> Vec<FilePick> {
                all.iter()
                    .filter_map(|pick| local_pick(pick, &node.bodies))
                    .collect()
            };
            let made = ExportDefinition {
                name: if design {
                    String::new()
                } else {
                    assembly.name(component)
                },
                bodies: node
                    .bodies
                    .iter()
                    .map(|&i| ExportBody {
                        name: bodies[i].name,
                        color: bodies[i].color,
                        shape: bodies[i].shape,
                        placements,
                        face_colors: bodies[i].face_colors,
                    })
                    .collect(),
                instances: instances
                    .iter()
                    .map(|&(child, definition, transform)| ExportInstance {
                        definition,
                        transform,
                        name: assembly.occurrence_name(child),
                    })
                    .collect(),
                // A named Reference Geometry body alone in a component
                // (mitcad#3441).
                body_product: !design
                    && match node.bodies.as_slice() {
                        [only] => {
                            own_products.get(*only).copied().unwrap_or(false)
                                && !bodies[*only].name.trim().is_empty()
                        }
                        _ => false,
                    },
                annotations: here
                    .iter()
                    .map(|placed| {
                        let mut file = placed.file.clone();
                        file.a = picks(&placed.file.a);
                        file.b = picks(&placed.file.b);
                        file.on = file
                            .on
                            .and_then(|on| here.iter().position(|other| other.index == on));
                        file
                    })
                    .collect(),
            };
            let home: Vec<_> = here.iter().map(|a| (a.index, a.gap)).collect();
            if design {
                definitions[0] = made;
                homes[0] = home;
                continue;
            }
            let key: DefinitionKey = (
                component,
                node.bodies.clone(),
                instances
                    .iter()
                    .map(|(child, definition, transform)| {
                        (*child, *definition, transform_bits(transform))
                    })
                    .collect(),
                here.iter().map(|a| a.index).collect(),
            );
            let index = *known.entry(key).or_insert_with(|| {
                definitions.push(made);
                homes.push(home);
                definitions.len() - 1
            });
            of_path.insert(occurrences, index);
        }
        let shown = definitions[0].annotations.len();
        let views = if annotations.views && shown > 0 {
            self.file_views(frame, shown)
        } else {
            Vec::new()
        };
        let tree = ExportTree { definitions, views };
        match self.kernel().write_step_tree(path, &tree, options) {
            Ok(unwritten) => {
                report_written(annotations.given, &homes, &unwritten, annotations.report);
                Ok(true)
            }
            Err(KernelError::Unsupported(_)) => Ok(false),
            Err(e) => Err(kernel_error(e)),
        }
    }
}
