// SPDX-License-Identifier: MIT
//! Modifier volumes (mitcad#6068): closed meshes that change the infill
//! density of the part they lie in, as the slicers' projects keep them.
//!
//! - **PrusaSlicer** (`src/libslic3r/Format/3mf.cpp` of version 2.9.2,
//!   `_generate_volumes` and `_add_model_config_file_to_archive`): the
//!   volumes of an object are runs of triangles of one mesh, each a
//!   `<volume firstid lastid>` of `Metadata/Slic3r_PE_model.config` with its
//!   `volume_type`, `ParameterModifier` for a modifier, and its settings
//!   (`fill_density`).
//! - **The Bambu Studio family** (`bbs_3mf.cpp` of OrcaSlicer 2.3.0,
//!   `_handle_start_config_volume` and `_generate_volumes_new`; Bambu Studio
//!   and QIDI Studio read the same): each volume is a mesh object of its
//!   own that a component of the object places, and a `<part id subtype>` of
//!   `Metadata/model_settings.config`, `modifier_part` for a modifier, with
//!   its settings (`sparse_infill_density`).
//! - **UltiMaker Cura** (`plugins/3MFReader/ThreeMFReader.py` of version
//!   5.10.0): a mesh object of its own with per-model settings as its
//!   metadata, `cura:infill_mesh` and `cura:infill_sparse_density`.
//!
//! In all three a later volume (in Cura one of a higher
//! `infill_mesh_order`) counts where two overlap. The formats are
//! described here from their readers; no code of theirs is used.
//!
//! [`crate::write`] writes [`Model::modifiers`](crate::Model::modifiers) as
//! mesh objects beside the parts; [`join`] puts them into their part's mesh
//! as PrusaSlicer has them. [`crate::read`] takes the modifiers that set an
//! infill density out of the parts.

use std::collections::HashMap;

use roxmltree::{Document, Node};

use crate::Mesh;

/// A modifier volume of a part.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Modifier {
    pub name: String,
    /// The part it changes, an index into the model's parts; it is placed
    /// wherever the part is.
    pub part: usize,
    /// Closed, in the part's coordinates.
    pub mesh: Mesh,
    /// The infill density it sets, percent: read from the slicer's
    /// settings. Not written: the settings are ([`Self::metadata`], a
    /// slicer's files).
    pub density: f64,
    /// The mesh object's own metadata, as a part's.
    pub metadata: Vec<(String, String)>,
}

/// The triangles of `extra` put after those of `mesh`, unpainted and in
/// the part's colour; the run they take, its first and last triangle.
pub fn join(mesh: &mut Mesh, extra: &Mesh) -> (usize, usize) {
    let first = mesh.triangles.len();
    let offset = mesh.vertices.len() as u32;
    mesh.vertices.extend_from_slice(&extra.vertices);
    mesh.triangles
        .extend(extra.triangles.iter().map(|t| t.map(|v| v + offset)));
    let count = mesh.triangles.len();
    if !mesh.triangle_colors.is_empty() {
        mesh.triangle_colors.resize(count, None);
    }
    for paint in &mut mesh.triangle_paint {
        paint.values.resize(count, String::new());
    }
    (first, count.max(1) - 1)
}

/// The triangles of `mesh` that `keep` takes, with the vertices they use in
/// the mesh's own order: a mesh taken out of a [`join`] is the one put in.
fn picked(mesh: &Mesh, keep: &dyn Fn(usize) -> bool) -> Mesh {
    let mut out = Mesh {
        triangles: (0..mesh.triangles.len())
            .filter(|&t| keep(t))
            .map(|t| mesh.triangles[t])
            .collect(),
        ..Mesh::default()
    };
    let mut used = vec![false; mesh.vertices.len()];
    for v in out.triangles.iter().flatten() {
        used[*v as usize] = true;
    }
    let mut index = vec![0u32; mesh.vertices.len()];
    for (v, vertex) in mesh.vertices.iter().enumerate() {
        if used[v] {
            index[v] = out.vertices.len() as u32;
            out.vertices.push(*vertex);
        }
    }
    for v in out.triangles.iter_mut().flatten() {
        *v = index[*v as usize];
    }
    let list = |values: &[String]| -> Vec<String> {
        values
            .iter()
            .enumerate()
            .filter(|(t, _)| keep(*t))
            .map(|(_, v)| v.clone())
            .collect()
    };
    out.triangle_colors = mesh
        .triangle_colors
        .iter()
        .enumerate()
        .filter(|(t, _)| keep(*t))
        .map(|(_, c)| *c)
        .collect();
    out.triangle_paint = mesh
        .triangle_paint
        .iter()
        .map(|p| crate::TrianglePaint {
            attribute: p.attribute.clone(),
            values: list(&p.values),
        })
        .collect();
    if out.triangle_colors.iter().all(Option::is_none) {
        out.triangle_colors.clear();
    }
    out.triangle_paint
        .retain(|p| p.values.iter().any(|v| !v.is_empty()));
    out
}

/// A run of an object's triangles that is a modifier, or a mesh object that
/// is one.
#[derive(Debug, Clone, PartialEq)]
struct Entry {
    name: Option<String>,
    density: f64,
}

/// The modifiers a slicer's settings files name that set an infill density.
#[derive(Debug, Default)]
pub(crate) struct Settings {
    /// By the id of the object: each run of triangles.
    runs: HashMap<u32, Vec<(usize, usize, Entry)>>,
    /// By the id of the object and that of the mesh object it places.
    parts: HashMap<(u32, u32), Entry>,
}

/// A density as a setting writes it (`40%`, `40`), percent.
pub(crate) fn percent(text: &str) -> Option<f64> {
    text.trim()
        .trim_end_matches('%')
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|v| (0.0..=100.0).contains(v))
}

/// The value of a settings element's `<metadata key="…" value="…"/>`.
fn setting<'a>(node: &Node<'a, '_>, key: &str) -> Option<&'a str> {
    node.children()
        .filter(|n| n.has_tag_name("metadata"))
        .find(|n| n.attribute("key") == Some(key))
        .and_then(|n| n.attribute("value"))
}

impl Settings {
    /// Adds the modifiers of a slicer's settings file.
    pub(crate) fn add(&mut self, document: &Document<'_>) {
        let number = |node: &Node<'_, '_>, name: &str| -> Option<u32> {
            node.attribute(name)?.trim().parse().ok()
        };
        let named = |node: &Node<'_, '_>| setting(node, "name").map(str::to_owned);
        for object in document
            .root_element()
            .children()
            .filter(|n| n.has_tag_name("object"))
        {
            let Some(id) = number(&object, "id") else {
                continue;
            };
            for volume in object.children().filter(Node::is_element) {
                if volume.has_tag_name("volume") {
                    let modifier = setting(&volume, "volume_type") == Some("ParameterModifier")
                        || setting(&volume, "modifier") == Some("1");
                    if let (true, Some(first), Some(last), Some(density)) = (
                        modifier,
                        number(&volume, "firstid"),
                        number(&volume, "lastid"),
                        setting(&volume, "fill_density").and_then(percent),
                    ) && first <= last
                    {
                        let entry = Entry {
                            name: named(&volume),
                            density,
                        };
                        self.runs.entry(id).or_default().push((
                            first as usize,
                            last as usize,
                            entry,
                        ));
                    }
                } else if volume.has_tag_name("part")
                    && volume.attribute("subtype") == Some("modifier_part")
                    && let (Some(part), Some(density)) = (
                        number(&volume, "id"),
                        setting(&volume, "sparse_infill_density").and_then(percent),
                    )
                {
                    let entry = Entry {
                        name: named(&volume),
                        density,
                    };
                    self.parts.insert((id, part), entry);
                }
            }
        }
    }

    /// The name and density of the mesh object `part` that the object
    /// `object` places, when it is a modifier.
    pub(crate) fn part(&self, object: u32, part: u32) -> Option<(Option<String>, f64)> {
        self.parts
            .get(&(object, part))
            .map(|e| (e.name.clone(), e.density))
    }

    /// Takes the runs of the object `object` that are modifiers out of its
    /// mesh. Nothing when they are not runs of it (triangles left out of
    /// the mesh move them) or nothing else would be left.
    pub(crate) fn split(&self, object: u32, mesh: &mut Mesh, part: usize) -> Vec<Modifier> {
        let Some(runs) = self.runs.get(&object) else {
            return Vec::new();
        };
        let count = mesh.triangles.len();
        let within = |t: usize| {
            runs.iter()
                .any(|(first, last, _)| (*first..=*last).contains(&t))
        };
        if runs.iter().any(|(_, last, _)| *last >= count) || (0..count).all(within) {
            return Vec::new();
        }
        let out: Vec<Modifier> = runs
            .iter()
            .map(|(first, last, entry)| Modifier {
                name: entry.name.clone().unwrap_or_default(),
                part,
                mesh: picked(mesh, &|t| (*first..=*last).contains(&t)),
                density: entry.density,
                metadata: Vec::new(),
            })
            .collect();
        // A run that is not a closed volume of its own is no zone of ours.
        if out.iter().any(|m| m.mesh.check_closed().is_err()) {
            return Vec::new();
        }
        *mesh = picked(mesh, &|t| !within(t));
        out
    }
}

/// The infill density a mesh object's own metadata sets as Cura's infill
/// mesh, percent; none when it is none.
pub(crate) fn infill_mesh(metadata: &[(String, String)]) -> Option<f64> {
    let value = |key: &str| {
        metadata
            .iter()
            .find(|(name, _)| name.rsplit(':').next() == Some(key))
            .map(|(_, value)| value.trim())
    };
    value("infill_mesh")
        .is_some_and(|v| v.eq_ignore_ascii_case("true"))
        .then(|| value("infill_sparse_density").and_then(percent))
        .flatten()
}
