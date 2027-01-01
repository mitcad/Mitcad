// SPDX-License-Identifier: MIT
//! USDZ export (mitcad#123): the bodies as shaded meshes in the design's
//! component hierarchy, with their appearances as materials, for AR viewers
//! and other programs that read USD. The model builds a
//! [`mitcad_usdz::Scene`] from the kernel's face meshes
//! ([`Kernel::face_meshes`]) and `mitcad-usdz` writes it.
//!
//! - Each placement of a body is a mesh under the `Xform`s of the
//!   occurrences that place it (each with its placement in its parent), so
//!   the file keeps the components; a body of the root is a mesh of the
//!   root. In the components' coordinates each body is one mesh of the root.
//! - Writing all bodies leaves out hidden ones: hidden bodies, and bodies
//!   only hidden occurrences place; a placement by a hidden occurrence is
//!   left out. Listed bodies are written where they are shown, or by all
//!   their occurrences when none is shown, as the other formats.
//! - A body's appearance (else its colour from `colors` or its import,
//!   else the default look) is its material; faces with appearances of
//!   their own are subsets with theirs. A texture's image goes into the
//!   package and the meshes get texture coordinates from its projection,
//!   as the rendered view projects it; with the projection `uv`, a mesh
//!   body's own coordinates ([`FaceMeshes::uvs`], mitcad#1874; USD's `st`
//!   runs up the image as MitCad's v does), a body without them as box.
//! - With an animation (mitcad#1597, `usdz_animation`), the occurrences'
//!   `Xform`s and the bodies' meshes it moves get time-sampled placements;
//!   the meshes are written once.

use std::collections::BTreeMap;
use std::path::Path;

use mitcad_usdz::{Image, Material, Mesh, Node, Placement, Scene, Subset, TexCoords};
use mitcad_vec3::{cross, dot, sub};

use super::usdz_animation::{MeshPlaces, UsdzAnimation};
use super::{BodyKind, Exported, FaceMeshes, MeshTolerance, invalid, kernel_error};
use crate::appearance::{Appearance, ImageData, Projection, Texture, image_format};
use crate::document::{BodyView, Document, InstanceView, ModelError, PrintColors};
use crate::ids::{BodyUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::print_changes::{Bands, band_mesh};
use crate::transform::Transform;

/// An sRGB component in [0, 1] as linear light.
pub fn linear(c: f64) -> f64 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn placement(t: &Transform) -> Placement {
    Placement {
        linear: t.linear,
        translation: t.translation,
    }
}

/// The materials of the file, one per appearance (or colour), and their
/// images.
#[derive(Default)]
struct Materials {
    materials: Vec<Material>,
    /// The appearance or colour each material is made from.
    keys: BTreeMap<String, usize>,
    /// Texture parameters of each material with an image.
    textures: BTreeMap<usize, Texture>,
    images: Vec<Image>,
    warnings: Vec<String>,
}

impl Materials {
    /// The material of an appearance, made at its first use; `key` names it
    /// among the file's materials.
    fn of(&mut self, key: &str, appearance: &Appearance, folder: Option<&Path>) -> usize {
        if let Some(&index) = self.keys.get(key) {
            return index;
        }
        let index = self.materials.len();
        let mut texture = None;
        // Only the base colour image is written; a set without one
        // (mitcad#4093: other maps only) writes the colour.
        if let Some(t) = appearance.texture.as_ref().filter(|t| t.has_base_image()) {
            match texture_image(t, folder) {
                Ok((data, extension)) => {
                    texture = Some(self.images.len());
                    let name = mitcad_usdz::identifier(key);
                    let path = (1..)
                        .map(|n| match n {
                            1 => format!("textures/{name}.{extension}"),
                            n => format!("textures/{name}_{n}.{extension}"),
                        })
                        .find(|p| self.images.iter().all(|i| i.path != *p))
                        .expect("a free name exists");
                    self.images.push(Image { path, data });
                    self.textures.insert(index, t.clone());
                }
                Err(why) => self.warnings.push(format!(
                    "{}: {why}; its base color is written",
                    if appearance.name.is_empty() {
                        key
                    } else {
                        &appearance.name
                    }
                )),
            }
        }
        // UsdPreviewSurface has no transmission: light going through makes
        // the surface see-through, clear glass faintly visible.
        let opacity = appearance.opacity * (1.0 - 0.9 * appearance.transmission);
        self.materials.push(Material {
            name: key.to_owned(),
            // Written where the image is not: the display colour, the base
            // colour tinted (mitcad#3712).
            diffuse_color: appearance.display_color().map(linear),
            metallic: appearance.metalness,
            roughness: appearance.roughness,
            opacity,
            ior: appearance.ior,
            clearcoat: appearance.coat,
            clearcoat_roughness: appearance.coat_roughness,
            emissive_color: appearance
                .emission_color
                .map(|c| linear(c) * appearance.emission),
            // The texture's tint (mitcad#3712), with its image.
            tint: texture.and(
                appearance
                    .texture
                    .as_ref()
                    .and_then(|t| t.tint)
                    .map(|c| c.map(linear)),
            ),
            texture,
        });
        self.keys.insert(key.to_owned(), index);
        index
    }
}

/// A texture's image file: the embedded one, or the file at its path
/// (relative to `folder`, the design's); its bytes and extension.
fn texture_image(
    texture: &Texture,
    folder: Option<&Path>,
) -> Result<(Vec<u8>, &'static str), String> {
    image_file(texture.data.as_ref(), &texture.path, folder)
}

/// [`texture_image`] of any map of a texture set.
pub(super) fn image_file(
    data: Option<&ImageData>,
    file: &str,
    folder: Option<&Path>,
) -> Result<(Vec<u8>, &'static str), String> {
    let bytes = match data {
        Some(data) => data.bytes()?,
        None => {
            let path = Path::new(file);
            let path = if path.is_absolute() {
                path.to_path_buf()
            } else {
                match folder {
                    Some(folder) => folder.join(path),
                    None => {
                        return Err(format!(
                            "the texture image {file} is relative to the design's folder, which is not known"
                        ));
                    }
                }
            };
            std::fs::read(&path)
                .map_err(|e| format!("the texture image {} cannot be read ({e})", path.display()))?
        }
    };
    match image_format(&bytes) {
        Some("png") => Ok((bytes, "png")),
        Some(_) => Ok((bytes, "jpg")),
        None => Err(format!("the texture image {file} is no PNG or JPEG file")),
    }
}

/// Texture coordinates of a point on a surface facing `normal`, as the
/// rendered view projects the texture (`docs/rendering.md`, Materials):
/// planar takes (x, y); box takes (y, z) where the surface faces X most,
/// (x, z) where it faces Y, (x, y) where it faces Z; turned back by the
/// rotation and divided by the size of one repeat. Along the grain
/// (mitcad#2186) by the directions of the point's face (`grain`,
/// `appearance::grain_axes`; box where none are given), shifted by the
/// placed body's `grain_offset` (mm, mitcad#2605). A texture around an axis
/// has its place from [`split_rings`].
fn project(
    texture: &Texture,
    p: [f64; 3],
    normal: [f64; 3],
    grain: Option<&([f64; 3], [f64; 3])>,
    grain_offset: [f64; 2],
) -> [f32; 2] {
    repeats_at(texture, projected(texture, p, normal, grain, grain_offset)).map(|v| v as f32)
}

/// Where [`project`] puts a point, in mm: before the rotation and the
/// repeat's size.
pub(super) fn projected(
    texture: &Texture,
    p: [f64; 3],
    normal: [f64; 3],
    grain: Option<&([f64; 3], [f64; 3])>,
    grain_offset: [f64; 2],
) -> [f64; 2] {
    let [x, y, z] = normal.map(f64::abs);
    match (texture.projection, grain) {
        (Projection::Grain, Some(axes)) => {
            let [a, b] = crate::appearance::grain_point(axes, p);
            [a + grain_offset[0], b + grain_offset[1]]
        }
        (Projection::Planar, _) => [p[0], p[1]],
        // A body without texture coordinates of its own (mitcad#1862;
        // `export_usdz` writes them where the mesh has them): as box.
        _ if x >= y.max(z) => [p[1], p[2]],
        _ if y >= z => [p[0], p[2]],
        _ => [p[0], p[1]],
    }
}

/// The texture coordinates of a place laid out in mm ([`projected`]): turned
/// back by the rotation and divided by the size of one repeat.
pub(super) fn repeats_at(texture: &Texture, [a, b]: [f64; 2]) -> [f64; 2] {
    let (sin, cos) = texture.rotation.sin_cos();
    let u = (a * cos + b * sin) / texture.size[0];
    let v = (-a * sin + b * cos) / texture.size[1];
    [u, v]
}

/// Texture coordinates (mm) of the triangles that lie around an axis
/// (mitcad#8222), None for the others; empty when the mesh has none.
type RingCoords = Vec<Option<[[f64; 2]; 3]>>;

/// Splits the triangles whose texture lies around an axis
/// ([`Projection::Rings`]) so that the image can be read in a straight line
/// between their corners; what else is kept per triangle or by triangle
/// follows. `along` is the body's grain direction.
fn split_rings(
    faces: &mut FaceMeshes,
    starts: &mut [u32],
    triangle_material: &mut Vec<usize>,
    subsets: &mut [Subset],
    textures: &BTreeMap<usize, Texture>,
    along: impl FnOnce() -> Option<[f64; 3]>,
) -> RingCoords {
    let size_of = |material: &usize| {
        textures
            .get(material)
            .filter(|t| t.projection == Projection::Rings)
            .map(|t| t.size)
    };
    if triangle_material.iter().all(|m| size_of(m).is_none()) {
        return Vec::new();
    }
    let corners = |t: &[u32; 3]| t.map(|i| faces.vertices[i as usize]);
    let per_face: Vec<Vec<[[f64; 3]; 3]>> = starts
        .windows(2)
        .map(|range| {
            faces
                .triangles
                .get(range[0] as usize..range[1] as usize)
                .unwrap_or_default()
                .iter()
                .map(corners)
                .collect()
        })
        .collect();
    let rings = crate::appearance::ring_faces(&per_face, along());
    let own = faces.uvs.len() == faces.vertices.len();
    let mut triangles = Vec::with_capacity(faces.triangles.len());
    let mut materials = Vec::with_capacity(faces.triangles.len());
    let mut coords = Vec::with_capacity(faces.triangles.len());
    // Where each old triangle's pieces begin.
    let mut moved = Vec::with_capacity(faces.triangles.len() + 1);
    let mut face = 0;
    for (index, t) in std::mem::take(&mut faces.triangles).into_iter().enumerate() {
        while face + 1 < rings.len() && starts[face + 1] as usize <= index {
            face += 1;
        }
        moved.push(triangles.len() as u32);
        let material = triangle_material[index];
        let Some(size) = size_of(&material) else {
            triangles.push(t);
            materials.push(material);
            coords.push(None);
            continue;
        };
        let at = t.map(|i| i as usize);
        let points = at.map(|i| faces.vertices[i]);
        let normals = at.map(|i| faces.normals.get(i).copied().unwrap_or_default());
        for piece in rings[face].split(points, size) {
            let first = faces.vertices.len() as u32;
            for w in piece.weights {
                let mixed = |of: &[[f64; 3]; 3]| -> [f64; 3] {
                    std::array::from_fn(|k| (0..3).map(|c| w[c] * of[c][k]).sum())
                };
                faces.vertices.push(mixed(&points));
                let normal = mixed(&normals);
                faces
                    .normals
                    .push(mitcad_vec3::unit(normal).unwrap_or(normals[0]));
                if own {
                    let uvs = at.map(|i| faces.uvs[i]);
                    faces.uvs.push(std::array::from_fn(|k| {
                        (0..3).map(|c| w[c] * uvs[c][k]).sum()
                    }));
                }
            }
            triangles.push([first, first + 1, first + 2]);
            materials.push(material);
            coords.push(Some(piece.points.map(|p| p.at)));
        }
    }
    moved.push(triangles.len() as u32);
    for start in starts.iter_mut() {
        *start = moved[(*start as usize).min(moved.len() - 1)];
    }
    for (count, range) in faces.face_triangles.iter_mut().zip(starts.windows(2)) {
        *count = range[1] - range[0];
    }
    for subset in subsets {
        subset.triangles = subset
            .triangles
            .iter()
            .flat_map(|&t| moved[t as usize]..moved[t as usize + 1])
            .collect();
    }
    faces.triangles = triangles;
    *triangle_material = materials;
    coords
}

impl<K: Kernel> Document<K> {
    /// A USDZ file of the bodies (see the module documentation).
    /// `instances` are the placements in the design's coordinates (within
    /// the occurrence asked for), none for the components' coordinates;
    /// `within_depth` the length of that occurrence's path (0 without one);
    /// `all` when all bodies are written; `animation` the time-sampled
    /// placements (mitcad#1597), checked here against what is written.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn export_usdz(
        &self,
        path: &str,
        chosen: &[&BodyView<'_, K::Shape>],
        all: bool,
        tolerance: &MeshTolerance,
        color: impl Fn(BodyUid) -> Option<[f64; 3]>,
        instances: Option<&[InstanceView]>,
        within_depth: usize,
        folder: Option<&Path>,
        animation: Option<&UsdzAnimation>,
        print_colors: bool,
    ) -> Result<Exported, ModelError> {
        let mut exported = Exported::default();
        let mut materials = Materials::default();
        let name = Path::new(path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Mitcad");
        let mut root = Node::new(name);
        // Nodes by occurrence path, made as placements need them.
        let mut nodes: BTreeMap<Vec<OccurrenceUid>, Node> = BTreeMap::new();
        // Where each body's meshes go (mitcad#1597): the node's path and
        // the mesh's index in it.
        let mut mesh_places = MeshPlaces::new();
        for body in chosen {
            let attributes = self.body_attributes(body.uid);
            if all && !attributes.visible {
                exported.skipped.push((body.uid, "hidden".to_owned()));
                continue;
            }
            let kind = self.kernel().body_kind(body.shape).map_err(kernel_error)?;
            if kind == BodyKind::Empty {
                if all {
                    exported
                        .skipped
                        .push((body.uid, "an empty body".to_owned()));
                    continue;
                }
                return Err(invalid(format!("{} is empty", body.name)));
            }
            // Where the body goes: occurrence paths (empty: the root).
            let paths: Vec<Vec<OccurrenceUid>> = match instances {
                None => vec![Vec::new()],
                Some(instances) => {
                    let mine: Vec<&InstanceView> =
                        instances.iter().filter(|i| i.body == body.uid).collect();
                    // Shown: the body and the occurrences on its path, those
                    // below the occurrence asked for (which is written even
                    // when it is hidden).
                    let assembly = self.assembly();
                    let shown_below = |i: &InstanceView| {
                        attributes.visible
                            && i.path
                                .iter()
                                .skip(within_depth)
                                .all(|o| assembly.occurrence(*o).is_some_and(|o| o.visible))
                    };
                    let shown: Vec<&InstanceView> = mine
                        .iter()
                        .copied()
                        .filter(|i| {
                            if within_depth == 0 {
                                i.visible
                            } else {
                                shown_below(i)
                            }
                        })
                        .collect();
                    if all && shown.is_empty() && !mine.is_empty() {
                        exported
                            .skipped
                            .push((body.uid, "in hidden occurrences only".to_owned()));
                        continue;
                    }
                    let placed = if shown.is_empty() { mine } else { shown };
                    if placed.is_empty() {
                        vec![Vec::new()]
                    } else {
                        placed.iter().map(|i| i.path.clone()).collect()
                    }
                }
            };
            let mut faces = self
                .kernel()
                .face_meshes(body.shape, tolerance)
                .map_err(|e| invalid(super::body_failure(&body.name, body.uid, &e)))?;
            if faces.triangles.is_empty() {
                return Err(invalid(format!("{} has no triangles", body.name)));
            }
            // Print colours by height (mitcad#1596): a mesh per placement,
            // cut where its filament changes.
            if print_colors {
                let places = mesh_places.entry(body.uid).or_default();
                for occurrences in paths {
                    let transform = instances
                        .and_then(|all| {
                            all.iter()
                                .find(|i| i.body == body.uid && i.path == occurrences)
                        })
                        .map_or(Transform::IDENTITY, |i| i.transform);
                    let at = instances.map(|_| occurrences.as_slice());
                    let colors = self.print_colors(body.uid, at, &transform);
                    for note in &colors.notes {
                        let note = format!("{}: {note}", body.name);
                        if !exported.warnings.contains(&note) {
                            exported.warnings.push(note);
                        }
                    }
                    let mesh = print_color_mesh(
                        &body.name,
                        &faces,
                        &transform,
                        &colors,
                        kind == BodyKind::Sheet,
                        &mut materials,
                    );
                    // Where it goes, for the animation's samples
                    // (mitcad#1597).
                    let node = if occurrences.is_empty() {
                        &mut root
                    } else {
                        nodes
                            .entry(occurrences.clone())
                            .or_insert_with(|| Node::new(""))
                    };
                    places.push((occurrences, node.meshes.len()));
                    node.meshes.push(mesh);
                }
                exported.bodies.push(body.uid);
                continue;
            }
            // The body's material, and those of faces of their own.
            let fallback = || {
                let mut look = Appearance::default();
                match color(body.uid) {
                    Some(c) => {
                        look.base_color = c;
                        let [r, g, b] = c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
                        // Keys that no appearance id has (a space).
                        (format!("color {r:02x}{g:02x}{b:02x}"), look)
                    }
                    None => ("default look".to_owned(), look),
                }
            };
            let (key, look) = match self
                .shown_appearance(body.uid)
                .and_then(|id| self.appearance(id))
            {
                Some(appearance) => (appearance.id.clone(), appearance.clone()),
                None => fallback(),
            };
            let material = materials.of(&key, &look, folder);
            // The first triangle of each face.
            let mut starts = Vec::with_capacity(faces.face_triangles.len() + 1);
            let mut total = 0u32;
            for count in &faces.face_triangles {
                starts.push(total);
                total += count;
            }
            starts.push(total);
            let mut triangle_material = vec![material; faces.triangles.len()];
            let mut subsets = Vec::new();
            for (id, indices) in self.face_appearance_indices(body.uid) {
                let Some(appearance) = self.appearance(&id) else {
                    continue;
                };
                let face_material = materials.of(&id, appearance, folder);
                let triangles: Vec<u32> = indices
                    .iter()
                    .filter(|&&f| f + 1 < starts.len())
                    .flat_map(|&f| starts[f]..starts[f + 1])
                    .collect();
                if triangles.is_empty() {
                    continue;
                }
                for &t in &triangles {
                    triangle_material[t as usize] = face_material;
                }
                subsets.push(Subset {
                    name: format!("Faces_{id}"),
                    triangles,
                    material: face_material,
                });
            }
            let rings = split_rings(
                &mut faces,
                &mut starts,
                &mut triangle_material,
                &mut subsets,
                &materials.textures,
                || self.body_grain(body.uid),
            );
            // Texture coordinates when a material of the mesh has an image:
            // per corner, each triangle by its own material's projection and
            // its facet's normal; by the mesh's own coordinates where the
            // projection is `uv` and the mesh has them (mitcad#1874).
            let own = faces.uvs.len() == faces.vertices.len();
            let textured = triangle_material
                .iter()
                .any(|m| materials.textures.contains_key(m));
            // Whether a material of the mesh lays its images along the
            // grain: each placement then takes the body's grain offset
            // there (mitcad#2605), its own texture coordinates.
            let along_grain = triangle_material.iter().any(|m| {
                materials
                    .textures
                    .get(m)
                    .is_some_and(|t| t.projection == Projection::Grain)
            });
            // The grain's directions of each face (mitcad#2186), when a
            // material lays its images along the grain; along the body's
            // own grain where its Build panel sets one (mitcad#2604).
            let body_grain = if along_grain {
                self.body_grain(body.uid)
            } else {
                None
            };
            let grain: Vec<([f64; 3], [f64; 3])> = if along_grain {
                starts
                    .windows(2)
                    .map(|range| {
                        crate::appearance::grain_axes_along(
                            faces
                                .triangles
                                .get(range[0] as usize..range[1] as usize)
                                .unwrap_or_default()
                                .iter()
                                .map(|t| t.map(|i| faces.vertices[i as usize])),
                            body_grain,
                        )
                    })
                    .collect()
            } else {
                Vec::new()
            };
            // The texture coordinates with a placement's grain offset (mm).
            let tex_coords_at = |offset: [f64; 2]| {
                textured.then(|| {
                    let mut face = 0;
                    let mut st = Vec::with_capacity(faces.triangles.len() * 3);
                    for (index, (t, m)) in
                        faces.triangles.iter().zip(&triangle_material).enumerate()
                    {
                        while face + 1 < starts.len() && starts[face + 1] as usize <= index {
                            face += 1;
                        }
                        let [a, b, c] = t.map(|i| faces.vertices[i as usize]);
                        let normal = cross(sub(b, a), sub(c, a));
                        let around = rings.get(index).copied().flatten();
                        for (k, p) in [a, b, c].into_iter().enumerate() {
                            st.push(match materials.textures.get(m) {
                                Some(texture) if own && texture.projection == Projection::Uv => {
                                    faces.uvs[t[k] as usize].map(|v| v as f32)
                                }
                                Some(texture) if around.is_some() => {
                                    let at = around.unwrap_or_default()[k];
                                    repeats_at(texture, at).map(|v| v as f32)
                                }
                                Some(texture) => {
                                    project(texture, p, normal, grain.get(face), offset)
                                }
                                None => [0.0, 0.0],
                            });
                        }
                    }
                    TexCoords::FaceVarying(st)
                })
            };
            // Along the grain each placement shows its own part of the
            // images (mitcad#2605), named as the shaded and the rendered
            // view name it (`grain_key`); otherwise all placements share
            // one set of coordinates.
            let placed_tex_coords: Vec<Option<TexCoords>> = if along_grain {
                paths
                    .iter()
                    .map(|occurrences| {
                        let path = occurrences
                            .iter()
                            .map(|o| o.to_string())
                            .collect::<Vec<_>>()
                            .join("/");
                        tex_coords_at(crate::appearance::grain_offset(
                            &crate::appearance::grain_key(&body.uid.to_string(), &path),
                        ))
                    })
                    .collect()
            } else {
                vec![tex_coords_at([0.0, 0.0])]
            };
            let mesh = Mesh {
                name: body.name.clone(),
                points: faces.vertices,
                normals: faces.normals,
                triangles: faces.triangles,
                tex_coords: None,
                double_sided: kind == BodyKind::Sheet,
                material,
                subsets,
                samples: Vec::new(),
            };
            let places = mesh_places.entry(body.uid).or_default();
            for (index, occurrences) in paths.into_iter().enumerate() {
                let node = if occurrences.is_empty() {
                    &mut root
                } else {
                    nodes
                        .entry(occurrences.clone())
                        .or_insert_with(|| Node::new(""))
                };
                places.push((occurrences, node.meshes.len()));
                let mut placed = mesh.clone();
                placed.tex_coords = placed_tex_coords
                    .get(index)
                    .or(placed_tex_coords.last())
                    .cloned()
                    .flatten();
                node.meshes.push(placed);
            }
            exported.bodies.push(body.uid);
        }
        if exported.bodies.is_empty() {
            return Err(invalid("there are no shown bodies to export"));
        }
        // The occurrences' nodes, nested: each path's node under its
        // parent path's, deepest first.
        let mut paths: Vec<Vec<OccurrenceUid>> = nodes.keys().cloned().collect();
        for path in paths.clone() {
            for depth in 1..path.len() {
                let parent = path[..depth].to_vec();
                if !nodes.contains_key(&parent) {
                    nodes.insert(parent.clone(), Node::new(""));
                    paths.push(parent);
                }
            }
        }
        // The animation's samples (mitcad#1597), with every node in place.
        if let Some(animation) = animation {
            exported.animation =
                Some(self.usdz_samples(animation, &mut root, &mut nodes, &mesh_places)?);
        }
        // Deepest first, so that a node has its children when it goes into
        // its parent; siblings in the order the occurrences were made.
        paths.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
        for path in paths {
            let mut node = nodes.remove(&path).expect("every path has a node");
            let occurrence = *path.last().expect("not the root");
            node.name = self.assembly().occurrence_name(occurrence);
            node.placement = placement(&self.placement(occurrence).unwrap_or(Transform::IDENTITY));
            if path.len() == 1 {
                root.children.push(node);
            } else {
                nodes
                    .get_mut(&path[..path.len() - 1])
                    .expect("the parent's node exists")
                    .children
                    .push(node);
            }
        }
        let Materials {
            materials: made,
            images,
            warnings,
            ..
        } = materials;
        let names = made.iter().map(|m| m.name.clone()).collect();
        let scene = Scene {
            root,
            materials: made,
            images,
            documentation: mitcad_appinfo::program(),
            animation: animation.map(|a| mitcad_usdz::Animation {
                fps: a.fps,
                times: a.times.clone(),
            }),
        };
        let data = mitcad_usdz::write(&scene).map_err(|e| invalid(e.to_string()))?;
        std::fs::write(path, data).map_err(|e| invalid(format!("cannot write {path}: {e}")))?;
        exported.materials = names;
        exported.warnings.extend(warnings);
        Ok(exported)
    }
}

/// A placement's mesh in its print colours (mitcad#1596): the body's
/// triangles cut at the layer boundaries of its filament changes, measured
/// along its print direction from its lowest point
/// ([`crate::print_changes::band_mesh`], as `model_render`'s print colours
/// cut them), the first band in the mesh's material and each other band a
/// subset with its filament's colour.
fn print_color_mesh(
    name: &str,
    faces: &FaceMeshes,
    transform: &Transform,
    colors: &PrintColors,
    double_sided: bool,
    materials: &mut Materials,
) -> Mesh {
    let height = |p: [f64; 3]| dot(transform.apply_point(p), colors.up);
    let (low, high) = faces
        .vertices
        .iter()
        .map(|&p| height(p))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), h| {
            (lo.min(h), hi.max(h))
        });
    let bands = Bands::new(colors.start, &colors.changes, low, high);
    let banded = band_mesh(
        &faces.vertices,
        &faces.normals,
        &faces.triangles,
        height,
        &bands.cuts,
    );
    let ids: Vec<usize> = bands
        .colors
        .iter()
        .map(|&c| {
            let look = Appearance {
                base_color: c,
                ..Appearance::default()
            };
            let [r, g, b] = c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
            // A key no appearance id has (a space).
            materials.of(&format!("print color {r:02x}{g:02x}{b:02x}"), &look, None)
        })
        .collect();
    let subsets = (1..ids.len())
        .filter_map(|b| {
            let triangles: Vec<u32> = banded
                .band
                .iter()
                .enumerate()
                .filter(|(_, band)| **band == b)
                .map(|(t, _)| t as u32)
                .collect();
            (!triangles.is_empty()).then(|| Subset {
                name: format!("PrintColor_{b}"),
                triangles,
                material: ids[b],
            })
        })
        .collect();
    Mesh {
        name: name.to_owned(),
        points: banded.vertices,
        normals: banded.normals,
        triangles: banded.triangles,
        tex_coords: None,
        double_sided,
        material: ids[0],
        subsets,
        samples: Vec::new(),
    }
}
