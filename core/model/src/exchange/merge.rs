// SPDX-License-Identifier: MIT
//! The bodies sent as one part (mitcad#5564, `ExportPlacement::merge`):
//! a 3MF file's bodies are one object of one part with one mesh, an STL
//! file's one mesh. The solid bodies, each at every placement written, are
//! joined as Combine's Join joins them (the kernel's union, within the
//! design's join tolerance when it has one); mesh bodies and surface bodies,
//! and solids the join cannot take, go into the part as they are, each
//! with a warning. The join happens in the export alone: the design's
//! bodies and their shapes stay as they are (the kernel's booleans make new
//! shapes from copies placed where the design shows them).
//!
//! The part keeps the colours shown: a joined face takes its body's face
//! colour (by its name, which the union keeps) or its body's colour, and a
//! triangle whose colour is not the part's carries its own, as faces
//! coloured on their own do (mitcad#2385). A 3MF part prints with one
//! material: bodies whose print settings name different materials are
//! refused in words.
//!
//! The union's faces are smooth: the print appearance of a joined body
//! (mitcad#6169) is not written, as its support marks are not, and a
//! warning says so; a body that goes into the part as it is keeps its
//! relief.

use std::collections::BTreeMap;

use crate::document::{BodyView, Document, ModelError};
use crate::exchange::{BodyKind, Exported, MeshTolerance, TriangleMesh};
use crate::ids::BodyUid;
use crate::kernel::{Kernel, KernelError};
use crate::transform::Transform;

use super::{FacePrint, invalid, some_prints};

/// What the merge of the bodies sent into one part did (mitcad#5564).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MergedPart {
    /// The part's name: the file's.
    pub name: String,
    /// The bodies whose solids were joined into one shape, in order.
    pub joined: Vec<BodyUid>,
    /// The bodies that went into the part as they are, and why.
    pub apart: Vec<(BodyUid, String)>,
    /// The part's mesh: its triangles and the volume they enclose (mm³).
    pub triangles: usize,
    pub volume: f64,
    /// A 3MF part's infill zones (mitcad#6068): those of every body in it,
    /// each its density (%) and its closed mesh where the design places the
    /// body, in the part's coordinates (mm).
    pub zones: Vec<(f64, TriangleMesh)>,
}

/// The union of the solid bodies' placed copies (mitcad#5564): the shape,
/// the bodies in it (indices into the bodies given) and the bodies left
/// apart with why. No shape when fewer than two copies take part: a single
/// solid goes into the part as it is.
struct Joined<S> {
    shape: Option<S>,
    joined: Vec<usize>,
    apart: Vec<(usize, String)>,
}

/// An sRGB colour as the 3MF writer rounds it.
fn bytes(color: [f64; 3]) -> [u8; 3] {
    super::color_bytes(color)
}

/// A colour that differs from the part's: `None` when it is the part's.
fn own_color(color: Option<[f64; 3]>, part: Option<[f64; 3]>) -> Option<[f64; 3]> {
    match (color, part) {
        (Some(c), Some(p)) if bytes(c) == bytes(p) => None,
        (c, _) => c,
    }
}

/// Appends a mesh at a placement to `into`, the triangles kept facing out
/// (a mirroring placement turns them).
fn append_placed(
    into: &mut Vec<[f64; 3]>,
    triangles: &mut Vec<[u32; 3]>,
    mesh: &TriangleMesh,
    at: &Transform,
) {
    let first = into.len() as u32;
    into.extend(mesh.vertices.iter().map(|v| at.apply_point(*v)));
    let mirrored = at.determinant() < 0.0;
    triangles.extend(mesh.triangles.iter().map(|t| {
        let [a, b, c] = t.map(|i| first + i);
        if mirrored { [a, c, b] } else { [a, b, c] }
    }));
}

impl<K: Kernel> Document<K> {
    /// The widest join tolerance of the components that `bodies` are of
    /// (the design's, or a copied component's own, mitcad#7119); None when
    /// all of them are made exactly.
    fn merge_tolerance(&self, bodies: impl Iterator<Item = BodyUid>) -> Option<f64> {
        bodies
            .filter_map(|body| match self.body_component(body) {
                Some(component) => self.component_join_tolerance(component),
                None => self.join_tolerance(),
            })
            .reduce(f64::max)
    }

    /// The union of `shapes` as a Combine's Join makes it: within
    /// `tolerance` when there is one (mitcad#397), else exact; an empty
    /// union of solids is an error.
    fn merge_union(
        &self,
        shapes: &[&K::Shape],
        tolerance: Option<f64>,
    ) -> Result<K::Shape, String> {
        let kernel = self.kernel();
        let united = match tolerance {
            Some(tolerance) => match kernel.unite_within(shapes, tolerance) {
                Err(KernelError::Unsupported(_)) => kernel.unite(shapes),
                result => result,
            },
            None => kernel.unite(shapes),
        }
        .map_err(|e| e.to_string())?;
        if matches!(kernel.solid_count(&united), Ok(0)) {
            return Err("the join gave an empty result".to_owned());
        }
        Ok(united)
    }

    /// Joins the solid bodies `solids` (each its index among the bodies
    /// written, its shape and its placements in the design) into one shape
    /// (mitcad#5564), within `tolerance` when there is one: all at once,
    /// else body by body, a body the union
    /// cannot take left apart with the kernel's reason. The bodies' shapes
    /// are not changed: the union is of placed copies.
    fn join_solids(
        &self,
        solids: &[(usize, &K::Shape, Vec<Transform>)],
        tolerance: Option<f64>,
    ) -> Joined<K::Shape> {
        let mut apart = Vec::new();
        // Each body's copies where the design places it.
        let mut copies: Vec<(usize, Vec<K::Shape>)> = Vec::new();
        for (index, shape, placements) in solids {
            let placed: Result<Vec<K::Shape>, KernelError> = placements
                .iter()
                .map(|t| self.kernel().transform_shape(shape, t, None))
                .collect();
            match placed {
                Ok(placed) if !placed.is_empty() => copies.push((*index, placed)),
                Ok(_) => {}
                Err(e) => apart.push((*index, e.to_string())),
            }
        }
        let count: usize = copies.iter().map(|(_, c)| c.len()).sum();
        if count < 2 {
            // Nothing to join: a single solid goes as it is.
            return Joined {
                shape: None,
                joined: Vec::new(),
                apart,
            };
        }
        let all: Vec<&K::Shape> = copies.iter().flat_map(|(_, c)| c.iter()).collect();
        if let Ok(shape) = self.merge_union(&all, tolerance) {
            return Joined {
                shape: Some(shape),
                joined: copies.iter().map(|(i, _)| *i).collect(),
                apart,
            };
        }
        // Body by body: the ones the union cannot take stay apart.
        let mut united: Option<K::Shape> = None;
        let mut joined = Vec::new();
        let mut alone = 0usize;
        for (index, placed) in &copies {
            let mut shapes: Vec<&K::Shape> = united.iter().collect();
            shapes.extend(placed.iter());
            let result = if shapes.len() == 1 {
                Ok(shapes[0].clone())
            } else {
                self.merge_union(&shapes, tolerance)
            };
            match result {
                Ok(shape) => {
                    united = Some(shape);
                    joined.push(*index);
                    alone = if joined.len() == 1 { placed.len() } else { 2 };
                }
                Err(why) => apart.push((*index, why)),
            }
        }
        if alone < 2 {
            // One copy of one body joined: it goes as it is too.
            apart.extend(
                joined
                    .iter()
                    .map(|index| (*index, "no other body could be joined with it".to_owned())),
            );
            return Joined {
                shape: None,
                joined: Vec::new(),
                apart,
            };
        }
        Joined {
            shape: united,
            joined,
            apart,
        }
    }

    /// The warning of a body that goes into the merged part as it is.
    fn merge_apart_warning(&self, uid: BodyUid, why: &str) -> String {
        format!(
            "{} goes into the one part as it is, not joined: {why}",
            self.body_name(uid)
        )
    }

    /// The warnings of the joined bodies whose print appearance is not
    /// written (mitcad#6169): the union's faces are smooth.
    fn merge_smooth_warnings(&self, joined: &[BodyUid], exported: &mut Exported) {
        for uid in joined {
            if self.print_appearance(*uid).is_some() {
                exported.warnings.push(format!(
                    "the print appearance of {} is not written: it is joined with the other bodies",
                    self.body_name(*uid)
                ));
            }
        }
    }

    /// The bodies to join of those written: (index, shape, placements) of
    /// each solid; the others' reasons for staying as they are.
    #[allow(clippy::type_complexity)]
    fn merge_solids<'s>(
        &self,
        chosen: &[&'s BodyView<'_, K::Shape>],
        placements: &dyn Fn(BodyUid) -> Vec<Transform>,
    ) -> (
        Vec<(usize, &'s K::Shape, Vec<Transform>)>,
        Vec<(usize, String)>,
    ) {
        let mut solids = Vec::new();
        let mut apart = Vec::new();
        for (index, body) in chosen.iter().enumerate() {
            match self.kernel().body_kind(body.shape) {
                Ok(BodyKind::Solid) => solids.push((index, body.shape, placements(body.uid))),
                Ok(BodyKind::Mesh) => apart.push((index, "it is a mesh body".to_owned())),
                Ok(BodyKind::Sheet) => apart.push((index, "it is a surface body".to_owned())),
                Ok(BodyKind::Empty) => {}
                Err(e) => apart.push((index, e.to_string())),
            }
        }
        (solids, apart)
    }

    /// An STL file's meshes merged into one (mitcad#5564): of each body
    /// written its mesh and placements, the joined solids replaced by their
    /// union's mesh at the design's origin. The bodies left apart are
    /// warned about in `exported`, and with `textures` (mitcad#6169) the
    /// joined ones whose print appearance the union does not have.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn merged_stl_meshes(
        &self,
        chosen: &[&BodyView<'_, K::Shape>],
        meshes: Vec<(TriangleMesh, Vec<Transform>)>,
        placements: &dyn Fn(BodyUid) -> Vec<Transform>,
        tolerance: &MeshTolerance,
        name: &str,
        textures: bool,
        exported: &mut Exported,
    ) -> Result<Vec<(TriangleMesh, Vec<Transform>)>, ModelError> {
        let (solids, mut apart) = self.merge_solids(chosen, placements);
        let within = self.merge_tolerance(solids.iter().map(|(index, ..)| chosen[*index].uid));
        let joined = self.join_solids(&solids, within);
        apart.extend(joined.apart);
        let mut out: Vec<(TriangleMesh, Vec<Transform>)> = Vec::new();
        if let Some(shape) = &joined.shape {
            let first = chosen[joined.joined[0]];
            let view = BodyView {
                uid: first.uid,
                name: first.name.clone(),
                shape,
            };
            let mesh = self.export_mesh(&view, tolerance)?;
            out.push((mesh, vec![Transform::IDENTITY]));
        }
        for (index, entry) in meshes.into_iter().enumerate() {
            if !joined.joined.contains(&index) {
                out.push(entry);
            }
        }
        apart.sort_by_key(|(index, _)| *index);
        let mut merged = MergedPart {
            name: name.to_owned(),
            joined: joined.joined.iter().map(|i| chosen[*i].uid).collect(),
            ..MergedPart::default()
        };
        for (index, why) in apart {
            let uid = chosen[index].uid;
            exported.warnings.push(self.merge_apart_warning(uid, &why));
            merged.apart.push((uid, why));
        }
        if textures {
            self.merge_smooth_warnings(&merged.joined, exported);
        }
        merged.triangles = out
            .iter()
            .map(|(mesh, placed)| mesh.triangles.len() * placed.len())
            .sum();
        exported.merged = Some(merged);
        Ok(out)
    }

    /// The Infill Zones (mitcad#6068) of the bodies of `parts`, each at its
    /// part's placements in the design, in the parts' order: the part they
    /// are merged into has the design's coordinates, and its zones are every
    /// body's, not its first one's.
    fn merged_zones(
        &self,
        parts: &[(BodyUid, String)],
        design: &[Vec<Transform>],
    ) -> Vec<(f64, TriangleMesh)> {
        let mut zones = Vec::new();
        for ((uid, _), placed) in parts.iter().zip(design) {
            let Some((_, def)) = self.infill_zones_on(*uid) else {
                continue;
            };
            for at in placed {
                for zone in &def.zones {
                    let own = TriangleMesh {
                        vertices: zone.vertices.clone(),
                        triangles: zone.triangles.clone(),
                    };
                    let mut mesh = TriangleMesh::default();
                    append_placed(&mut mesh.vertices, &mut mesh.triangles, &own, at);
                    zones.push((zone.density, mesh));
                }
            }
        }
        zones
    }

    /// A 3MF model's parts merged into one (mitcad#5564), before they are
    /// put on the bed: one part named `name` with one mesh in the design's
    /// coordinates at the identity, the joined solids' union and the other
    /// parts' meshes at their placements, in the colours shown; one
    /// placement, which every placement of the bodies (`part_of`) becomes.
    /// With a slicer's settings, the part prints with the first part's
    /// (bodies of different materials are refused). `textures` as for
    /// [`Document::merged_stl_meshes`]. With `alphas` a triangle in the
    /// part's colour kept with another alpha than the part's (mitcad#6675)
    /// carries its own colour too.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn merge_3mf_parts(
        &self,
        name: &str,
        chosen: &[&BodyView<'_, K::Shape>],
        placements: &dyn Fn(BodyUid) -> Vec<Transform>,
        tolerance: &MeshTolerance,
        parts: &mut Vec<mitcad_3mf::Part>,
        design: &mut Vec<Vec<Transform>>,
        face_prints: &mut Vec<Vec<FacePrint>>,
        settings: &mut Vec<crate::document::EffectivePrint>,
        part_of: &mut [Vec<(usize, usize)>],
        textures: bool,
        alphas: bool,
        exported: &mut Exported,
    ) -> Result<(), ModelError> {
        // One part, one material.
        if let Some(first) = settings.first() {
            let mut names: Vec<&str> = Vec::new();
            for s in settings.iter() {
                if !names.contains(&s.material.as_str()) {
                    names.push(s.material.as_str());
                }
            }
            if names.len() > 1 {
                return Err(invalid(format!(
                    "the bodies sent as one part print with different materials ({}): give them \
                     one material, or send them as parts of their own",
                    names.join(", ")
                )));
            }
            let first = first.clone();
            settings.clear();
            settings.push(first);
        }
        // The bodies written (sheet and empty ones were left out).
        let written: Vec<&BodyView<'_, K::Shape>> = chosen
            .iter()
            .copied()
            .filter(|b| exported.bodies.contains(&b.uid))
            .collect();
        let (solids, mut apart) = self.merge_solids(&written, placements);
        let within = self.merge_tolerance(solids.iter().map(|(index, ..)| written[*index].uid));
        let joined = self.join_solids(&solids, within);
        apart.extend(joined.apart);
        let merged_color = parts.first().and_then(|p| p.color);
        // Each body's colour as its part has it.
        let body_color = |uid: BodyUid| {
            exported
                .parts
                .iter()
                .position(|(u, _)| *u == uid)
                .and_then(|p| parts.get(p))
                .and_then(|p| p.color)
        };
        // The alpha each body's filament colour is kept with, and the
        // part's: its first body's (mitcad#6675).
        let body_alpha = |uid: BodyUid| alphas.then(|| self.body_filament_alpha(uid)).flatten();
        let merged_alpha = exported.parts.first().and_then(|(u, _)| body_alpha(*u));
        // A triangle's own colour: none when it prints as the part does.
        let triangle_color = |color: Option<[f64; 3]>, print: &FacePrint| {
            if print.material.is_some() || print.alpha != merged_alpha {
                color
            } else {
                own_color(color, merged_color)
            }
        };
        let mut vertices: Vec<[f64; 3]> = Vec::new();
        let mut triangles: Vec<[u32; 3]> = Vec::new();
        let mut colors: Vec<Option<[f64; 3]>> = Vec::new();
        let mut prints: Vec<FacePrint> = Vec::new();
        // Paintings by attribute, one value per triangle so far.
        let mut paints: Vec<mitcad_3mf::TrianglePaint> = Vec::new();
        let mut unpainted: Vec<BodyUid> = Vec::new();
        if let Some(shape) = &joined.shape {
            let first = written[joined.joined[0]];
            let view = BodyView {
                uid: first.uid,
                name: first.name.clone(),
                shape,
            };
            let (mesh, faces) = self.export_mesh_with_faces(&view, tolerance, true, None)?;
            // Each joined face's colour and filament by its name, of the
            // body it came from.
            let mut by_name: BTreeMap<String, (Option<[f64; 3]>, FacePrint)> = BTreeMap::new();
            for &index in &joined.joined {
                let body = written[index];
                let own = body_color(body.uid);
                let own_alpha = body_alpha(body.uid);
                let face_alphas = if alphas {
                    self.face_filament_alphas(body.uid)
                } else {
                    BTreeMap::new()
                };
                let face_colors: BTreeMap<usize, [f64; 3]> = self
                    .face_colors(body.uid)
                    .into_iter()
                    .map(|f| (f.face, f.color))
                    .collect();
                let face_materials: BTreeMap<usize, String> = self
                    .face_material_indices(body.uid)
                    .into_iter()
                    .flat_map(|(m, faces)| faces.into_iter().map(move |f| (f, m.clone())))
                    .collect();
                if let Ok(infos) = self.kernel().faces(body.shape) {
                    for (f, info) in infos.iter().enumerate() {
                        let colored = face_colors.get(&f).copied();
                        let print = FacePrint {
                            material: face_materials.get(&f).cloned(),
                            alpha: if colored.is_some() {
                                face_alphas.get(&f).copied()
                            } else {
                                own_alpha
                            },
                        };
                        for n in &info.names {
                            by_name
                                .entry(n.clone())
                                .or_insert((colored.or(own), print.clone()));
                        }
                    }
                }
                // A joined body's support marks are on faces the union
                // remade.
                if exported
                    .parts
                    .iter()
                    .zip(parts.iter())
                    .any(|((u, _), p)| *u == body.uid && !p.mesh.triangle_paint.is_empty())
                {
                    unpainted.push(body.uid);
                }
            }
            let union_faces = self.kernel().faces(shape).unwrap_or_default();
            let unnamed = (
                body_color(first.uid),
                FacePrint {
                    material: None,
                    alpha: body_alpha(first.uid),
                },
            );
            for f in &faces {
                let (color, print) = union_faces
                    .get(*f as usize)
                    .and_then(|info| info.names.iter().find_map(|n| by_name.get(n)))
                    .unwrap_or(&unnamed)
                    .clone();
                colors.push(triangle_color(color, &print));
                prints.push(print);
            }
            append_placed(&mut vertices, &mut triangles, &mesh, &Transform::IDENTITY);
        }
        // The other parts' meshes at their placements in the design.
        for (p, part) in parts.iter().enumerate() {
            let uid = exported.parts.get(p).map(|(u, _)| *u);
            if uid.is_some_and(|u| joined.joined.iter().any(|&index| written[index].uid == u)) {
                continue;
            }
            let mesh = TriangleMesh {
                vertices: part.mesh.vertices.clone(),
                triangles: part.mesh.triangles.clone(),
            };
            let part_prints = face_prints.get(p).map_or(&[][..], Vec::as_slice);
            // What the part's triangles without a colour of their own print
            // in: its body's look.
            let part_print = FacePrint {
                material: None,
                alpha: uid.and_then(body_alpha),
            };
            for at in design.get(p).map_or(&[][..], Vec::as_slice) {
                let before = triangles.len();
                append_placed(&mut vertices, &mut triangles, &mesh, at);
                for t in 0..(triangles.len() - before) {
                    let own = part.mesh.triangle_colors.get(t).copied().flatten();
                    let (color, print) = match own {
                        Some(c) => (Some(c), part_prints.get(t).cloned().unwrap_or_default()),
                        None => (part.color, part_print.clone()),
                    };
                    colors.push(triangle_color(color, &print));
                    prints.push(print);
                }
                for paint in &part.mesh.triangle_paint {
                    let at_paint = match paints.iter().position(|q| q.attribute == paint.attribute)
                    {
                        Some(k) => k,
                        None => {
                            paints.push(mitcad_3mf::TrianglePaint {
                                attribute: paint.attribute.clone(),
                                values: vec![String::new(); before],
                            });
                            paints.len() - 1
                        }
                    };
                    let values = &mut paints[at_paint].values;
                    values.resize(before, String::new());
                    values.extend(
                        (0..(triangles.len() - before))
                            .map(|t| paint.values.get(t).cloned().unwrap_or_default()),
                    );
                }
            }
        }
        for paint in &mut paints {
            paint.values.resize(triangles.len(), String::new());
        }
        let mesh = mitcad_3mf::Mesh {
            vertices,
            triangles,
            triangle_colors: if colors.iter().any(Option::is_some) {
                colors
            } else {
                Vec::new()
            },
            triangle_paint: paints,
        };
        let mut merged = MergedPart {
            name: name.to_owned(),
            joined: joined.joined.iter().map(|i| written[*i].uid).collect(),
            triangles: mesh.triangles.len(),
            volume: mesh.volume(),
            zones: self.merged_zones(&exported.parts, design),
            ..MergedPart::default()
        };
        apart.sort_by_key(|(index, _)| *index);
        for (index, why) in apart {
            let uid = written[index].uid;
            exported.warnings.push(self.merge_apart_warning(uid, &why));
            merged.apart.push((uid, why));
        }
        if textures {
            self.merge_smooth_warnings(&merged.joined, exported);
        }
        for uid in unpainted {
            exported.warnings.push(format!(
                "the support marks of {} are not written: it is joined with the other bodies",
                self.body_name(uid)
            ));
        }
        let Some(first) = exported
            .parts
            .first()
            .map(|(u, _)| *u)
            .or_else(|| written.first().map(|b| b.uid))
        else {
            return Err(invalid("there are no solid or mesh bodies to export"));
        };
        *parts = vec![mitcad_3mf::Part {
            name: name.to_owned(),
            color: merged_color,
            mesh,
            placements: vec![mitcad_3mf::Placement::IDENTITY],
            metadata: Vec::new(),
        }];
        *design = vec![vec![Transform::IDENTITY]];
        *face_prints = vec![some_prints(prints)];
        exported.parts = vec![(first, name.to_owned())];
        // Every placement of the bodies is the one part's one placement.
        for placed in part_of.iter_mut() {
            for entry in placed.iter_mut() {
                *entry = (0, 0);
            }
        }
        exported.merged = Some(merged);
        Ok(())
    }
}
