// SPDX-License-Identifier: MIT
//! Preview images of the design (mitcad#1486): `model_render`'s scene,
//! camera and picture. The bodies drawn are placed as the design places
//! them ([`Document::instances`]), with their appearances (the body's, its
//! single faces', else an imported colour, else the view's body colour);
//! the camera frames their bounding boxes. `mitcad-preview` draws them; it
//! knows no document. Nothing here changes the document.
//!
//! - `bodies`: the bodies the design shows (light bulbs, hidden
//!   occurrences, isolation), all, or those named; `hidden` leaves some out.
//! - Names: a body id (`F2.b0`), a feature id (`F7`: its bodies), a
//!   component id (`C1`: its bodies wherever placed), an occurrence path
//!   (`O1/O4`, or by names `Arm:1/Pin:2`: what it places), or a body's name.
//! - Each body is meshed once per picture, within a thousandth of its
//!   box's diagonal (0.01 to 0.5 mm) and 12 degrees, as the 3D view meshes
//!   it, on a copy of its shape. A mesh body is shaded with its sharp
//!   edges kept, as the 3D view draws it (mitcad#2852, `crease_shaded`).
//! - `colors`, `highlight`, `section` and `explode` (mitcad#1487):
//!   [`inspect`].
//! - `overlay` (mitcad#1488, `preview/overlay.rs`): what Print Analysis'
//!   functions find (or the bodies failed features read), drawn over the
//!   bodies, with its summary.
//! - The image references and decals the design shows (mitcad#7204,
//!   `preview/images.rs`), as the 3D view draws them; the camera does not
//!   frame them.
//! - `format: "svg"` (mitcad#1736, `preview/lines.rs`): line art, the
//!   edges the drawings' projection sees, instead of a shaded picture.

use std::collections::BTreeMap;
use std::str::FromStr;
use std::time::Instant;

use mitcad_preview::raster::{self, Mesh, Scene, Style};
pub use mitcad_preview::{
    Aabb, Background, Camera, Fit, Frame, Projection, RenderArgs, SavedView, Selection, View, png,
    resolve_camera,
};
// The inspection options and several views (mitcad#1487).
pub use mitcad_preview::{Inspect, views};

mod inspect;
use mitcad_vec3::{cross, dot, scale, unit};

use crate::document::{Document, InstanceView, ModelError};
use crate::exchange::{BodyKind, FaceMeshes, MeshTolerance};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::transform::Transform;

// The overlay's analyses (mitcad#1488).
mod overlay;

// Bodies absurdly far apart (mitcad#7853).
mod far;

// Line art as SVG (mitcad#1736): the edges seen, hidden lines removed.
mod lines;

// Image references and decals (mitcad#7204).
mod images;

// Mesh bodies shaded with their sharp edges kept (mitcad#2852).
#[cfg(test)]
mod shading_tests;
// The bodies' names made once, when first asked for (mitcad#5994).
#[cfg(test)]
mod lazy_names_tests;
pub use lines::LineArt;
pub use mitcad_preview::Format;

/// The bodies' names a picture's warnings and progress use, as
/// [`Document::body_name`] gives them, made once and only when the first
/// is asked for (mitcad#5994): a name per body drawn, each making every
/// body's names, was quadratic in the bodies, and the saved picture of an
/// imported building (12 600 bodies) spent minutes on names no warning
/// used.
pub(crate) struct LazyBodyNames<'a, K: Kernel> {
    document: &'a Document<K>,
    names: std::cell::OnceCell<BTreeMap<BodyUid, String>>,
}

impl<'a, K: Kernel> LazyBodyNames<'a, K> {
    pub(crate) fn new(document: &'a Document<K>) -> Self {
        Self {
            document,
            names: std::cell::OnceCell::new(),
        }
    }

    /// The body's name ([`Document::body_name`]'s).
    pub(crate) fn name(&self, uid: BodyUid) -> String {
        self.names
            .get_or_init(|| self.document.body_display_names())
            .get(&uid)
            .cloned()
            .unwrap_or_else(|| uid.to_string())
    }

    /// Whether the names were made (for the tests).
    #[cfg(test)]
    pub(crate) fn made(&self) -> bool {
        self.names.get().is_some()
    }
}

/// Encodings at most per picture for the byte budget, and the longer
/// side a smaller picture never goes below (`ui_screenshot`'s).
pub const BUDGET_ATTEMPTS: usize = 8;
pub const BUDGET_MIN_SIDE: u32 = 64;

fn invalid(message: impl Into<String>) -> ModelError {
    ModelError::Invalid(message.into())
}

/// The camera and the bodies of a picture.
#[derive(Debug, Clone)]
pub struct PreviewPlan {
    pub camera: Camera,
    pub warnings: Vec<String>,
    /// The placements drawn.
    pub instances: Vec<InstanceView>,
    /// Which of them lie absurdly far from what the camera looks at
    /// (mitcad#7853); empty where none does, as in nearly every design.
    pub apart: Vec<bool>,
}

/// One encoded picture.
#[derive(Debug, Clone, PartialEq)]
pub struct Encoded {
    pub png: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// Triangles and edge segments drawn.
    pub triangles: usize,
    pub edges: usize,
}

/// The picture within the byte budget.
#[derive(Debug, Clone, PartialEq)]
pub enum Inline {
    /// The full picture fits.
    Full,
    /// A smaller one does.
    Smaller(Encoded),
    /// None did: the smallest tried.
    TooLarge {
        bytes: usize,
        width: u32,
        height: u32,
    },
}

/// A preview picture.
#[derive(Debug, Clone)]
pub struct Preview {
    pub camera: Camera,
    pub warnings: Vec<String>,
    /// The bodies drawn, each once, in the order they were drawn.
    pub bodies: Vec<BodyUid>,
    /// The picture at the size asked for.
    pub full: Encoded,
    pub inline: Inline,
    /// Milliseconds: meshing (and the scene), drawing, encoding.
    pub mesh_ms: f64,
    pub raster_ms: f64,
    pub encode_ms: f64,
    /// The overlay's summary (mitcad#1488), when one is drawn.
    pub overlay: Option<serde_json::Value>,
    /// Milliseconds the overlay's analysis took (in `mesh_ms` too).
    pub overlay_ms: f64,
}

/// The occurrence path as text (`O1/O4`; empty for the root).
fn path_text(path: &[OccurrenceUid]) -> String {
    path.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("/")
}

fn occurrence_path(text: &str) -> Option<Vec<OccurrenceUid>> {
    text.split('/')
        .map(|part| OccurrenceUid::from_str(part).ok())
        .collect()
}

impl<K: Kernel> Document<K> {
    /// Which placements an id names (see the module documentation).
    fn named_instances(
        &self,
        id: &str,
        instances: &[InstanceView],
    ) -> Result<Vec<bool>, ModelError> {
        let id = id.trim();
        let mask: Vec<bool> = if let Ok(body) = BodyUid::from_str(id) {
            instances.iter().map(|i| i.body == body).collect()
        } else if let Ok(feature) = FeatureUid::from_str(id) {
            instances
                .iter()
                .map(|i| i.body.feature == feature)
                .collect()
        } else if let Ok(component) = ComponentUid::from_str(id) {
            instances.iter().map(|i| i.component == component).collect()
        } else if let Some(path) = occurrence_path(id) {
            instances
                .iter()
                .map(|i| i.path.starts_with(&path))
                .collect()
        } else {
            let below = format!("{id}/");
            instances
                .iter()
                .map(|i| {
                    i.name == id
                        || (!i.path_name.is_empty()
                            && (i.path_name == id || i.path_name.starts_with(&below)))
                })
                .collect()
        };
        if mask.iter().any(|&m| m) {
            Ok(mask)
        } else {
            Err(invalid(format!(
                "{id} names no body placed in the design (a body, feature or component id such as F2.b0, F2 or C1, an occurrence path such as O1/O4, or a body's name)"
            )))
        }
    }

    /// The placements `ids` name together.
    fn named_mask(
        &self,
        ids: &[String],
        instances: &[InstanceView],
    ) -> Result<Vec<bool>, ModelError> {
        let mut mask = vec![false; instances.len()];
        for id in ids {
            for (m, hit) in mask.iter_mut().zip(self.named_instances(id, instances)?) {
                *m |= hit;
            }
        }
        Ok(mask)
    }

    /// Every placement of a body at the marker.
    fn preview_instances(&self) -> Vec<InstanceView> {
        let bodies: std::collections::BTreeSet<BodyUid> =
            self.bodies().iter().map(|b| b.uid).collect();
        self.instances()
            .into_iter()
            .filter(|i| bodies.contains(&i.body))
            .collect()
    }

    /// The bounding box of a placement, in the design's coordinates.
    fn instance_box(&self, instance: &InstanceView) -> Option<Aabb> {
        let shape = self.body_shape(instance.body)?;
        let b = self.kernel().bounding_box(shape).ok()??;
        Aabb::of_points(b.corners().map(|c| instance.transform.apply_point(c)))
    }

    /// The bounding box of placements, in the design's coordinates.
    fn instances_box(&self, instances: &[&InstanceView]) -> Option<Aabb> {
        instances
            .iter()
            .filter_map(|instance| self.instance_box(instance))
            .reduce(Aabb::union)
    }

    /// `model_render`'s camera and bodies, without drawing: what every
    /// quality frames (the ray traced picture of mitcad#1489 too). Where
    /// the bodies are in groups absurdly far apart, "all" of them are those
    /// of the group the application's Fit frames (mitcad#7853).
    pub fn preview_camera(&self, args: &RenderArgs) -> Result<PreviewPlan, ModelError> {
        let all = self.preview_instances();
        let isolation = self.isolation();
        let isolated = |i: &InstanceView| {
            isolation.is_empty()
                || isolation.iter().any(|item| match item.body {
                    Some(body) => i.body == body && path_text(&i.path) == item.occurrence,
                    None => occurrence_path(&item.occurrence)
                        .is_some_and(|path| i.path.starts_with(&path)),
                })
        };
        let mut drawn: Vec<bool> = match &args.bodies {
            Selection::Visible => all.iter().map(|i| i.visible && isolated(i)).collect(),
            Selection::All => vec![true; all.len()],
            Selection::Items(ids) => self.named_mask(ids, &all)?,
        };
        if !args.hidden.is_empty() {
            let hidden = self.named_mask(&args.hidden, &all)?;
            for (d, h) in drawn.iter_mut().zip(hidden) {
                *d &= !h;
            }
        }
        let mut instances: Vec<InstanceView> = all
            .iter()
            .zip(&drawn)
            .filter(|(_, d)| **d)
            .map(|(i, _)| i.clone())
            .collect();
        // Moved apart (mitcad#1487): fit frames them where they are drawn.
        let mut all = all;
        if args.inspect.explode != 0.0 {
            let offsets = self.explode_offsets(&instances, args.inspect.explode);
            let mut moved = offsets.into_iter();
            for (instance, d) in all.iter_mut().zip(&drawn) {
                if *d && let Some(offset) = moved.next() {
                    inspect::moved(instance, offset);
                }
            }
            instances = all
                .iter()
                .zip(&drawn)
                .filter(|(_, d)| **d)
                .map(|(i, _)| i.clone())
                .collect();
        }
        let mut warnings = Vec::new();
        if instances.is_empty() {
            warnings.push("no body is drawn".to_owned());
        }
        // The bodies drawn in groups absurdly far apart: worked out when
        // they are framed, or drawn with an orthographic depth.
        let groups: std::cell::OnceCell<far::FarGroups> = std::cell::OnceCell::new();
        let grouped = || {
            groups.get_or_init(|| {
                let boxes = instances.iter().map(|i| self.instance_box(i)).collect();
                far::FarGroups::new(boxes, args.size)
            })
        };
        let (bounds, explicit) = match &args.fit {
            Fit::Default => (grouped().framed(), false),
            Fit::All => (grouped().framed(), true),
            Fit::Items(ids) => {
                let mask = self.named_mask(ids, &all)?;
                let named: Vec<&InstanceView> = all
                    .iter()
                    .zip(mask)
                    .filter(|(_, m)| *m)
                    .map(|(i, _)| i)
                    .collect();
                (self.instances_box(&named), true)
            }
            Fit::Box(b) => (Some(*b), true),
        };
        let saved: Vec<SavedView> = self
            .named_views()
            .iter()
            .map(|v| SavedView {
                name: v.name.clone(),
                eye: v.eye,
                target: v.target,
                up: v.up,
                perspective: v.perspective,
                height: v.height,
            })
            .collect();
        let (camera, more) = resolve_camera(
            &args.view,
            args.projection,
            Frame { bounds, explicit },
            args.aspect(),
            &saved,
        )
        .map_err(invalid)?;
        warnings.extend(more);
        let apart = match camera.projection {
            Projection::Orthographic => grouped().apart(&camera),
            Projection::Perspective => Vec::new(),
        };
        Ok(PreviewPlan {
            camera,
            warnings,
            instances,
            apart,
        })
    }

    /// A picture begins in a model job (the live server's `model_render`,
    /// mitcad#5519): for tests the job's delay
    /// ([`crate::RecomputeMonitor::set_test_delay`]) makes it that much
    /// longer, ending early on a cancel; a cancelled job stops. Without a
    /// job (the headless server) nothing.
    fn picture_begins(&self) -> Result<(), ModelError> {
        if let Some(monitor) = self.monitor() {
            monitor.test_pause();
        }
        self.export_stopped()
    }

    /// The placement `position` of `total` of a picture in a model job
    /// (mitcad#5519): the job's progress shows the body it draws and how
    /// far the picture is; a cancelled job stops before the body.
    fn picture_step(
        &self,
        position: usize,
        total: usize,
        body: BodyUid,
        names: &LazyBodyNames<'_, K>,
    ) -> Result<(), ModelError> {
        if let Some(monitor) = self.monitor() {
            monitor.evaluating(&names.name(body));
            // The cancel is the check below, with the memory guard's reason.
            let _ = monitor.enter(position, total);
        }
        self.export_stopped()
    }

    /// The scene of the placements: each body meshed once. A cancelled
    /// model job stops between the bodies (mitcad#5519).
    fn preview_scene(
        &self,
        instances: &[InstanceView],
        looks: &inspect::Looks,
        print_colors: bool,
        apart: &[bool],
        warnings: &mut Vec<String>,
    ) -> Result<(Scene, Vec<BodyUid>), ModelError> {
        struct Meshed {
            faces: FaceMeshes,
            kind: BodyKind,
            colors: Vec<[f64; 3]>,
            see_through: bool,
            surfaces: Vec<u32>,
        }
        let mut meshed: BTreeMap<BodyUid, Option<Meshed>> = BTreeMap::new();
        let mut scene = Scene::default();
        let mut bodies = Vec::new();
        // (A set beside the list: a search of the list per placement was
        // quadratic in the bodies, mitcad#5994.)
        let mut listed = std::collections::BTreeSet::new();
        let names = LazyBodyNames::new(self);
        for (index, instance) in instances.iter().enumerate() {
            self.picture_step(index, instances.len(), instance.body, &names)?;
            let entry = meshed.entry(instance.body).or_insert_with(|| {
                self.mesh_body(instance.body, &names, warnings).map(
                    |(faces, kind, colors, see_through)| Meshed {
                        faces,
                        kind,
                        colors,
                        see_through,
                        surfaces: self.face_surfaces(instance.body),
                    },
                )
            });
            let Some(body) = entry else {
                continue;
            };
            if listed.insert(instance.body) {
                bodies.push(instance.body);
            }
            let transparent = instance.transparent || body.see_through;
            let base = body.colors.first().copied().unwrap_or(raster::BODY_COLOR);
            // colors and highlight (mitcad#1487); a cut face has the body's
            // colour.
            let look = looks.instances.get(index).cloned().unwrap_or_default();
            let mut mesh = placed_mesh(
                &body.faces,
                &instance.transform,
                Mesh {
                    face_colors: look.face_colors(&body.colors),
                    face_surfaces: body.surfaces.clone(),
                    cap_color: Some(look.color.unwrap_or(base)),
                    edge_color: if transparent {
                        base.map(|c| (c * 0.6 * 255.0).round() as u8)
                    } else {
                        raster::EDGE_COLOR
                    },
                    transparent,
                    double_sided: body.kind == BodyKind::Sheet,
                    faceted: body.kind == BodyKind::Mesh,
                    apart: apart.get(index).copied().unwrap_or(false),
                    ..Mesh::default()
                },
            );
            // The print colours by height (mitcad#1596).
            if print_colors {
                self.print_color_mesh(&mut mesh, instance, &names, warnings);
            }
            scene.meshes.push(mesh);
        }
        Ok((scene, bodies))
    }

    /// A placed mesh in the colours of the filaments its placement prints
    /// with by height (mitcad#1596, [`crate::print_changes`]): its
    /// triangles cut at the layer boundaries of the changes, measured
    /// along its print direction from its lowest point, each face's piece
    /// in a band a face of its own in that band's colour (so the boundary
    /// is drawn as an edge). The shape is not touched.
    fn print_color_mesh(
        &self,
        mesh: &mut Mesh,
        instance: &InstanceView,
        names: &LazyBodyNames<'_, K>,
        warnings: &mut Vec<String>,
    ) {
        let colors = self.print_colors(
            instance.body,
            Some(instance.path.as_slice()),
            &instance.transform,
        );
        // (The name only for a note, mitcad#5994.)
        let name = if colors.notes.is_empty() {
            String::new()
        } else {
            names.name(instance.body)
        };
        for note in &colors.notes {
            let note = format!("{name}: {note}");
            if !warnings.contains(&note) {
                warnings.push(note);
            }
        }
        let height = |p: [f64; 3]| dot(p, colors.up);
        let (low, high) = mesh
            .vertices
            .iter()
            .map(|&p| height(p))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), h| {
                (lo.min(h), hi.max(h))
            });
        if low > high {
            return;
        }
        let bands = crate::print_changes::Bands::new(colors.start, &colors.changes, low, high);
        let banded = crate::print_changes::band_mesh(
            &mesh.vertices,
            &mesh.normals,
            &mesh.triangles,
            height,
            &bands.cuts,
        );
        // Each original triangle's face.
        let mut face_of = Vec::with_capacity(mesh.triangles.len());
        for (face, &count) in mesh.face_triangles.iter().enumerate() {
            face_of.extend(std::iter::repeat_n(face, count as usize));
        }
        let last = mesh.face_triangles.len();
        // Each face's surface (mitcad#1773); a band's piece of it is a
        // surface of its own, so a band's boundary stays an edge.
        let surface_of = |face: usize| -> (bool, u32) {
            match mesh.face_surfaces.get(face) {
                Some(&surface) => (true, surface),
                None => (false, face as u32),
            }
        };
        let mut groups: BTreeMap<(usize, usize), Vec<[u32; 3]>> = BTreeMap::new();
        for ((triangle, &source), &band) in banded
            .triangles
            .iter()
            .zip(&banded.source)
            .zip(&banded.band)
        {
            let face = face_of.get(source as usize).copied().unwrap_or(last);
            groups.entry((face, band)).or_default().push(*triangle);
        }
        let mut surfaces: BTreeMap<((bool, u32), usize), u32> = BTreeMap::new();
        let mut face_surfaces = Vec::with_capacity(groups.len());
        for &(face, band) in groups.keys() {
            let next = surfaces.len() as u32;
            face_surfaces.push(*surfaces.entry((surface_of(face), band)).or_insert(next));
        }
        mesh.vertices = banded.vertices;
        mesh.normals = banded.normals;
        mesh.triangles = Vec::with_capacity(banded.triangles.len());
        mesh.face_triangles = Vec::with_capacity(groups.len());
        mesh.face_colors = Vec::with_capacity(groups.len());
        mesh.face_surfaces = face_surfaces;
        for ((_, band), triangles) in groups {
            mesh.face_triangles.push(triangles.len() as u32);
            mesh.face_colors.push(bands.colors[band]);
            mesh.triangles.extend(triangles);
        }
        mesh.cap_color = Some(bands.colors[0]);
    }

    /// Each face's surface for the picture's edges (mitcad#1773), in the
    /// order [`Kernel::faces`] lists the faces: the faces the 3D view takes
    /// as one smooth surface share a number ([`Kernel::face_surface_groups`],
    /// mitcad#2148: the geometry's own rule, not the faces' names, so that
    /// a sweep's cylinder and the torus it runs into stay apart while two
    /// pieces of one cylinder do not), and the raster draws the side
    /// between them only where the surface creases, as the 3D view does.
    /// Empty when the kernel cannot tell (each face its own).
    fn face_surfaces(&self, uid: BodyUid) -> Vec<u32> {
        let Some(shape) = self.body_shape(uid) else {
            return Vec::new();
        };
        self.kernel().face_surface_groups(shape).unwrap_or_default()
    }

    /// A body's display mesh and each face's colour; None (with a
    /// warning) when it cannot be meshed or is empty.
    fn mesh_body(
        &self,
        uid: BodyUid,
        names: &LazyBodyNames<'_, K>,
        warnings: &mut Vec<String>,
    ) -> Option<(FaceMeshes, BodyKind, Vec<[f64; 3]>, bool)> {
        let shape = self.body_shape(uid)?;
        // The name only for a warning (mitcad#5994).
        let not_drawn =
            |e: &dyn std::fmt::Display| format!("{} ({uid}) is not drawn: {e}", names.name(uid));
        let kind = match self.kernel().body_kind(shape) {
            Ok(BodyKind::Empty) => return None,
            Ok(kind) => kind,
            Err(e) => {
                warnings.push(not_drawn(&e));
                return None;
            }
        };
        let diagonal = match self.kernel().bounding_box(shape) {
            Ok(Some(b)) => mitcad_vec3::norm(mitcad_vec3::sub(b.max, b.min)),
            _ => 0.0,
        };
        let tolerance = MeshTolerance {
            deviation: display_deviation(diagonal),
            angle: 12f64.to_radians(),
            face_triangles: 20_000,
            max_edge: 0.0,
        };
        let faces = match self.kernel().face_meshes(shape, &tolerance) {
            // A mesh body shaded with its sharp edges kept, as the 3D view
            // draws it (mitcad#2852).
            Ok(faces) if kind == BodyKind::Mesh => crease_shaded(faces),
            Ok(faces) => faces,
            Err(e) => {
                warnings.push(not_drawn(&e));
                return None;
            }
        };
        // A copy's appearance is its source's too (mitcad#3103).
        let look = self
            .shown_appearance(uid)
            .and_then(|id| self.appearance(id));
        let see_through = look.is_some_and(|a| a.opacity < 1.0 || a.transmission > 0.5);
        let (base, own) = self.body_display_colors(uid);
        let count = faces.face_triangles.len().max(1);
        let mut colors = vec![base; count];
        for (f, own) in own {
            if let Some(color) = colors.get_mut(f) {
                *color = own;
            }
        }
        Some((faces, kind, colors, see_through))
    }

    /// A body's display colours, as the picture and the shaded drawing
    /// views paint it (mitcad#2660): its appearance's display colour, else
    /// the colour its import gave it, else the neutral body colour; and the
    /// faces with appearances of their own, by their index in
    /// [`Kernel::faces`]' order, in theirs.
    pub fn body_display_colors(&self, uid: BodyUid) -> ([f64; 3], BTreeMap<usize, [f64; 3]>) {
        let look = self
            .shown_appearance(uid)
            .and_then(|id| self.appearance(id))
            .map(|a| a.display_color());
        let base = look.unwrap_or_else(|| self.imported_color(uid).unwrap_or(raster::BODY_COLOR));
        let mut faces = BTreeMap::new();
        for (id, indices) in self.face_appearance_indices(uid) {
            if let Some(appearance) = self.appearance(&id) {
                for f in indices {
                    faces.insert(f, appearance.display_color());
                }
            }
        }
        (base, faces)
    }

    /// `model_render`'s picture at `args.size`, and within `max_bytes`
    /// (the PNG's bytes) when given: drawn again smaller with the same
    /// camera, at most [`BUDGET_ATTEMPTS`] encodings in all, never below
    /// [`BUDGET_MIN_SIDE`] pixels on the longer side.
    pub fn render_preview(
        &self,
        args: &RenderArgs,
        max_bytes: Option<u64>,
    ) -> Result<Preview, ModelError> {
        let started = Instant::now();
        // In a model job (mitcad#5519) a cancel stops the picture before
        // each body and each drawing.
        self.picture_begins()?;
        let plan = self.preview_camera(args)?;
        let mut warnings = plan.warnings;
        let looks = self.preview_looks(&plan.instances, &args.inspect, &mut warnings);
        let (mut scene, bodies) = self.preview_scene(
            &plan.instances,
            &looks,
            args.inspect.print_colors,
            &plan.apart,
            &mut warnings,
        )?;
        // What an analysis finds, over the bodies drawn (mitcad#1488).
        let overlay_started = Instant::now();
        let overlay = match &args.overlay {
            Some(overlay) => {
                let drawn: Vec<&InstanceView> = plan
                    .instances
                    .iter()
                    .filter(|i| bodies.contains(&i.body))
                    .collect();
                let (meshes, summary) =
                    self.preview_overlay(overlay, &bodies, &drawn, &mut warnings)?;
                scene.overlays = meshes;
                Some(summary)
            }
            None => None,
        };
        let overlay_ms = elapsed(overlay_started);
        // Image references and decals (mitcad#7204).
        scene.images = self.preview_images(&plan.instances, &mut warnings)?;
        let prepared = raster::prepare(&scene);
        let inspection = raster::Inspection {
            section: args.inspect.section,
            accent_lines: looks.lines,
        };
        let mesh_ms = elapsed(started);
        let style = Style {
            background: args.background,
            edges: args.edges,
        };
        let (mut raster_ms, mut encode_ms) = (0.0, 0.0);
        let mut draw = |size: [u32; 2]| {
            let start = Instant::now();
            let picture = raster::render_with(&prepared, &plan.camera, size, &style, &inspection);
            raster_ms += elapsed(start);
            let start = Instant::now();
            let png = png::encode(
                picture.width,
                picture.height,
                picture.channels,
                &picture.pixels,
            );
            encode_ms += elapsed(start);
            Encoded {
                png,
                width: picture.width,
                height: picture.height,
                triangles: picture.triangles,
                edges: picture.edges,
            }
        };
        self.export_stopped()?;
        let full = draw(args.size);
        let inline = match max_bytes {
            Some(budget) if full.png.len() as u64 > budget => {
                let mut last = (full.png.len(), full.width, full.height);
                let mut found = None;
                for _ in 1..BUDGET_ATTEMPTS {
                    let (bytes, width, height) = last;
                    let longest = width.max(height);
                    if longest <= BUDGET_MIN_SIDE {
                        break;
                    }
                    // Bytes go with the area: the side by the root of the
                    // ratio, with a margin.
                    let factor = ((budget as f64 / bytes as f64).sqrt() * 0.9).min(0.9);
                    let mut factor = factor;
                    if f64::from(longest) * factor < f64::from(BUDGET_MIN_SIDE) {
                        factor = f64::from(BUDGET_MIN_SIDE) / f64::from(longest);
                    }
                    let side = |s: u32| ((f64::from(s) * factor).round() as u32).max(1);
                    self.export_stopped()?;
                    let encoded = draw([side(width), side(height)]);
                    last = (encoded.png.len(), encoded.width, encoded.height);
                    if encoded.png.len() as u64 <= budget {
                        found = Some(encoded);
                        break;
                    }
                }
                match found {
                    Some(encoded) => Inline::Smaller(encoded),
                    None => Inline::TooLarge {
                        bytes: last.0,
                        width: last.1,
                        height: last.2,
                    },
                }
            }
            _ => Inline::Full,
        };
        Ok(Preview {
            camera: plan.camera,
            warnings,
            bodies,
            full,
            inline,
            mesh_ms,
            raster_ms,
            encode_ms,
            overlay,
            overlay_ms,
        })
    }
}

/// The deviation (mm) a body is meshed within for a picture: a thousandth
/// of its box's diagonal, 0.01 to 0.5 mm.
fn display_deviation(diagonal: f64) -> f64 {
    (diagonal * 1e-3).clamp(0.01, 0.5)
}

fn elapsed(start: Instant) -> f64 {
    (start.elapsed().as_secs_f64() * 1e6).round() / 1e3
}

/// A mesh body's display mesh with its sharp edges kept (mitcad#2852), as
/// the 3D view shades mesh bodies (mitcad#2795): each face's nodes copied
/// once per smooth group of its triangles (neighbors parting by less than
/// [`mitcad_preview::CREASE_DEGREES`]) with a normal each, the triangles
/// without area left out. The kernel's normals of a face without a surface
/// are the averages of the triangles around each shared node, which round
/// off every hard edge and streak flat faces. Texture coordinates go with
/// the nodes they are copies of.
fn crease_shaded(faces: FaceMeshes) -> FaceMeshes {
    let shading = mitcad_preview::crease_shading_by_face(
        &faces.vertices,
        &faces.triangles,
        &faces.face_triangles,
        mitcad_preview::CREASE_DEGREES,
    );
    let uvs = if faces.uvs.is_empty() {
        Vec::new()
    } else {
        shading
            .sources
            .iter()
            .map(|&s| faces.uvs.get(s as usize).copied().unwrap_or_default())
            .collect()
    };
    FaceMeshes {
        vertices: shading
            .sources
            .iter()
            .map(|&s| faces.vertices[s as usize])
            .collect(),
        normals: shading.normals,
        triangles: shading.triangles,
        face_triangles: shading.face_triangles,
        uvs,
    }
}

/// A body's faces placed by `transform`, into `mesh` (its colours and
/// flags set): normals turned with the placement, the triangles' turn
/// kept counter-clockwise from outside where the placement mirrors.
fn placed_mesh(faces: &FaceMeshes, transform: &Transform, mut mesh: Mesh) -> Mesh {
    let m = transform.linear;
    let determinant = transform.determinant();
    // The inverse transpose up to a positive factor: the cofactors.
    let cofactors = [cross(m[1], m[2]), cross(m[2], m[0]), cross(m[0], m[1])];
    let sign = if determinant < 0.0 { -1.0 } else { 1.0 };
    let rigid_identity = *transform == Transform::IDENTITY;
    mesh.vertices = if rigid_identity {
        faces.vertices.clone()
    } else {
        faces
            .vertices
            .iter()
            .map(|&v| transform.apply_point(v))
            .collect()
    };
    mesh.normals = if rigid_identity {
        faces.normals.clone()
    } else {
        faces
            .normals
            .iter()
            .map(|&n| {
                let turned = scale(cofactors.map(|c| dot(c, n)), sign);
                unit(turned).unwrap_or(n)
            })
            .collect()
    };
    mesh.triangles = if determinant < 0.0 {
        faces.triangles.iter().map(|&[a, b, c]| [a, c, b]).collect()
    } else {
        faces.triangles.clone()
    };
    mesh.face_triangles = faces.face_triangles.clone();
    mesh
}
