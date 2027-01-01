// SPDX-License-Identifier: MIT
//! The relief of the appearances' height images on the bodies' print meshes
//! (mitcad#6169, Print Appearance; the setting is
//! `document/print_appearance.rs`, the triangles `mesh_tools/relief.rs`).
//!
//! A 3MF or STL export with `print_textures` cuts and moves the triangles
//! of the faces that have relief ([`Document::print_relief`]); every other
//! export writes the kernel's mesh as it is. The `print_appearance` query
//! tells the same per face ([`Document::print_appearance_report`]).
//!
//! - **Where the image lies.** On a plane where the rendered view shows it
//!   (`usdz::projected`, the projection the view and the USDZ export use).
//!   Round a cylinder's axis unrolled, the image's width round it, or along
//!   it where the texture follows the grain and the grain runs along the
//!   axis; round a full cylinder the repeat is changed to a whole number of
//!   turns, whatever the texture's rotation, so that no step shows. An image
//!   laid around an axis (`Projection::Rings`, mitcad#8222) lies so on both
//!   (`appearance::ring_faces`). A body
//!   placed several times has one mesh: it takes the grain's place of its
//!   first shown placement.
//! - **The image** is read as brightness between its pixels in a straight
//!   line, its darkest pixel 0 and its brightest 1, so that the relief is as
//!   deep as the setting says: a scanned veneer's whole relief may be one
//!   hundredth of the way from black to white. One of a single brightness is
//!   flat and gives no relief. One finer than half the detail is made
//!   coarser first (the mean of its pixels), so that single pixels do not
//!   stand out.
//! - **What stays smooth:** faces not picked, those of a kind the setting
//!   leaves out, faces that are neither planes nor cylinders, and faces
//!   whose appearance has no height image. Of a cylinder that a modelled
//!   thread is cut into the crests, which may be one face with the plain
//!   rest, are left out with the threads
//!   (`mesh_tools/thread_crests.rs`, mitcad#6749).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex};

use mitcad_image_trace::{self as image_trace, Grey};
use mitcad_vec3::{add, dot, scale, sub, unit};

use super::{TriangleMesh, invalid, kernel_error};
use crate::appearance::{Appearance, Projection, Texture};
use crate::datum::SurfaceGeometry;
use crate::document::{
    BodyView, Document, ModelError, PrintAppearance, PrintAppearanceFaces, PrintSmooth,
};
use crate::ids::{BodyUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::mesh_tools::relief::{
    MOST_TRIANGLES, ReliefError, ReliefFace, ReliefSurface, relief, round_axes, triangles_for,
};
use crate::mesh_tools::thread_crests::{
    CutCrests, RoundFace, ThreadCrests, cut_crests, thread_crests,
};
use crate::mesh_tools::{self, check};
use crate::transform::Transform;

/// An export with the relief (`print_textures`): where the design's image
/// files are, the folder the design was read from or saved to when None.
#[derive(Debug, Clone, Copy)]
#[doc(hidden)]
pub struct Textures<'a> {
    pub folder: Option<&'a Path>,
}

/// How far (mm) a face may be from the lowest point and still lie on the
/// bed.
const ON_BED: f64 = 1e-4;
/// How near (1 − cos) a face's normal is to straight down there.
const FLAT: f64 = 1e-6;
/// Two cylinders with axes and radii this near are one.
const SAME: f64 = 1e-5;
/// An image whose brightness spans less is flat: less than two steps of a
/// 16-bit one.
const FLAT_IMAGE: f64 = 2.5e-5;
/// Round the axis: this near to a whole or half turn is one (radians).
const TURN: f64 = 1e-3;

/// Why a face has no relief.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoRelief {
    /// It is not among the faces picked.
    NotPicked,
    /// It is of a kind left out.
    LeftOut,
    /// It is neither a plane nor a cylinder.
    Curved,
    /// Its appearance has no height image.
    NoImage,
    /// Its appearance's height image has one brightness only.
    Flat,
}

/// A body's print appearance face by face ([`Document::print_appearance_report`]).
#[derive(Debug, Clone, PartialEq)]
pub struct PrintAppearanceReport {
    pub setting: PrintAppearance,
    /// The faces the setting names, as the body has them now.
    pub named: BTreeSet<String>,
    /// Each face's reason to stay smooth, None for one with relief; in the
    /// kernel's order.
    pub faces: Vec<Option<NoRelief>>,
    /// The picked faces of each kind, whether left out or not.
    pub kinds: BTreeMap<PrintSmooth, usize>,
    /// The appearances of picked faces without a height image (ids).
    pub without_image: BTreeSet<String>,
    /// The appearances of picked faces whose height image is flat; found
    /// only when the mesh is asked for.
    pub flat_images: BTreeSet<String>,
    /// The appearances with one on picked faces and the depth each offers
    /// (its displacement map's amount), mm.
    pub amounts: BTreeMap<String, f64>,
    /// The color each face shows (sRGB, 0 to 1), as the view draws it.
    pub colors: Vec<[f64; 3]>,
    /// About how many triangles the body's mesh gets.
    pub triangles: usize,
    /// The body's mesh with the relief, each triangle's face with it; empty
    /// unless asked for.
    pub mesh: TriangleMesh,
    pub triangle_faces: Vec<u32>,
    /// The faces with relief on which a modelled thread's crests stay
    /// smooth: `triangle_faces` gives those of `crests[k]` the number `k`
    /// past the faces (mitcad#6749).
    pub crests: Vec<u32>,
    /// The detail that mesh is made with, coarser than the setting's where
    /// that would make more triangles than asked for.
    pub shown_detail: f64,
}

/// A face of the body's mesh: its triangles and surface.
struct MeshFace {
    triangles: Vec<usize>,
    area: f64,
    surface: Option<ReliefSurface>,
    /// Of a cylinder or a cone: how far round its axis it goes with the
    /// faces that continue it (radians), where that begins, and whether
    /// the body is outside it.
    round: Option<Round>,
}

#[derive(Debug, Clone, Copy)]
struct Round {
    turn: f64,
    start: f64,
    hollow: bool,
}

/// The cylinders of `faces` that no thread made or is on as far as their
/// names say (`kinds`): those that may have a modelled thread's crests.
fn round_faces(faces: &[MeshFace], kinds: &[BTreeSet<PrintSmooth>]) -> Vec<Option<RoundFace>> {
    faces
        .iter()
        .enumerate()
        .map(|(i, face)| match face.surface {
            Some(ReliefSurface::Cylinder {
                origin,
                axis,
                radius,
                ..
            }) if !is_thread(kinds, i) => Some(RoundFace {
                origin,
                axis,
                radius,
            }),
            _ => None,
        })
        .collect()
}

/// Whether face `i` is of the Threads kind.
fn is_thread(kinds: &[BTreeSet<PrintSmooth>], i: usize) -> bool {
    kinds
        .get(i)
        .is_some_and(|kinds| kinds.contains(&PrintSmooth::Threads))
}

/// A height image: its brightness, coarse enough for the detail, and the
/// brightness of its lowest place and from there to its highest.
struct Heights {
    grey: Arc<Grey>,
    lowest: f64,
    span: f64,
}

impl Heights {
    /// The brightness at texture coordinates, which repeat from 0 to 1; v
    /// runs up the image.
    fn at(&self, [u, v]: [f64; 2]) -> f64 {
        let (w, h) = (self.grey.width, self.grey.height);
        let x = u.rem_euclid(1.0) * w as f64 - 0.5;
        let y = (1.0 - v).rem_euclid(1.0) * h as f64 - 0.5;
        let (i, j) = (x.floor(), y.floor());
        let (s, t) = (x - i, y - j);
        let pixel = |di: i64, dj: i64| {
            let i = (i as i64 + di).rem_euclid(w as i64) as usize;
            let j = (j as i64 + dj).rem_euclid(h as i64) as usize;
            f64::from(self.grey.at(i, j))
        };
        let row = |dj: i64| pixel(0, dj) * (1.0 - s) + pixel(1, dj) * s;
        let brightness = row(0) * (1.0 - t) + row(1) * t;
        ((brightness - self.lowest) / self.span).clamp(0.0, 1.0)
    }
}

/// The height images read last, by the SHA-256 of their files: a card open
/// on a body asks for the same ones again at each change.
type ReadImage = (String, Arc<Grey>);
static READ: Mutex<Vec<ReadImage>> = Mutex::new(Vec::new());
const KEPT_IMAGES: usize = 4;

/// The height image of a texture, made coarser for the detail; None for one
/// of a single brightness.
fn heights(
    texture: &Texture,
    folder: Option<&Path>,
    detail: f64,
) -> Result<Option<Heights>, String> {
    let map = texture
        .displacement
        .as_ref()
        .ok_or_else(|| "it has no height image".to_owned())?;
    let known = |key: &str| {
        let read = READ.lock().ok()?;
        read.iter()
            .find(|(sha, _)| sha == key)
            .map(|(_, grey)| Arc::clone(grey))
    };
    let embedded = map.data.as_ref().map(|data| data.sha256().to_owned());
    let grey = match embedded.as_deref().and_then(known) {
        Some(grey) => grey,
        None => {
            let (bytes, extension) = super::usdz::image_file(map.data.as_ref(), &map.path, folder)?;
            let key = embedded.unwrap_or_else(|| crate::sha256::Sha256::of(&bytes).to_string());
            match known(&key) {
                Some(grey) => grey,
                None => {
                    let format = if extension == "png" { "png" } else { "jpeg" };
                    let grey = Arc::new(image_trace::decode(format, &bytes)?);
                    if let Ok(mut read) = READ.lock() {
                        read.push((key, Arc::clone(&grey)));
                        if read.len() > KEPT_IMAGES {
                            read.remove(0);
                        }
                    }
                    grey
                }
            }
        }
    };
    // The whole image's range, whatever the detail: the relief shown and the
    // one printed are equally deep.
    let (lowest, highest) = grey
        .values
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), v| {
            (low.min(*v), high.max(*v))
        });
    let (lowest, span) = (f64::from(lowest), f64::from(highest) - f64::from(lowest));
    if span <= FLAT_IMAGE {
        return Ok(None);
    }
    // Half the detail in pixels, at the finer of the image's two sides; a
    // power of two the image divides by, so that it still repeats.
    let pixels = (0..2)
        .map(|i| {
            let count = if i == 0 { grey.width } else { grey.height };
            0.5 * detail * count as f64 / texture.size[i]
        })
        .fold(f64::INFINITY, f64::min);
    let mut factor = 1usize;
    while (2 * factor) as f64 <= pixels
        && grey.width.is_multiple_of(2 * factor)
        && grey.height.is_multiple_of(2 * factor)
        && 2 * factor < grey.width.min(grey.height)
    {
        factor *= 2;
    }
    Ok(Some(Heights {
        grey: if factor == 1 {
            grey
        } else {
            Arc::new(grey.shrunk(factor))
        },
        lowest,
        span,
    }))
}

/// A cylinder's or cone's axis with one direction for both ways.
fn one_way(axis: [f64; 3]) -> [f64; 3] {
    let negative = axis
        .iter()
        .find(|c| c.abs() > 1e-9)
        .is_some_and(|c| *c < 0.0);
    if negative { scale(axis, -1.0) } else { axis }
}

/// The angles (radians) not covered by the `spans` (each a start and a
/// length), as the greatest gap: its end and its length; None when the
/// whole turn is covered.
fn greatest_gap(spans: &[(f64, f64)]) -> Option<(f64, f64)> {
    use std::f64::consts::TAU;
    let mut sorted: Vec<(f64, f64)> = spans
        .iter()
        .map(|(start, length)| (start.rem_euclid(TAU), *length))
        .collect();
    sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
    let first = sorted.first()?.0;
    let mut reach = first;
    let mut best: Option<(f64, f64)> = None;
    // Once more round: a span over the start covers what begins there.
    for (start, length) in sorted
        .iter()
        .copied()
        .chain(sorted.iter().map(|(s, l)| (s + TAU, *l)))
    {
        if start > reach + TURN && best.is_none_or(|(_, gap)| start - reach > gap) {
            best = Some((start, start - reach));
        }
        reach = reach.max(start + length);
    }
    best
}

impl<K: Kernel> Document<K> {
    /// The faces of a body's mesh with their surfaces.
    fn mesh_faces(
        &self,
        shape: &K::Shape,
        mesh: &TriangleMesh,
        of: &[u32],
        count: usize,
    ) -> Result<Vec<MeshFace>, ModelError> {
        let kernel = self.kernel();
        let mut surfaces: Vec<SurfaceGeometry> = kernel
            .face_geometries(shape)
            .map_err(kernel_error)?
            .into_iter()
            .map(|(_, surface)| surface)
            .collect();
        // Planes and cylinders stored as other surfaces count too.
        let others: Vec<usize> = (0..surfaces.len())
            .filter(|&i| matches!(surfaces[i], SurfaceGeometry::Other { .. }))
            .collect();
        if !others.is_empty()
            && let Ok(read) = kernel.recognised_face_geometries(shape, &others)
        {
            for (i, surface) in others.into_iter().zip(read) {
                surfaces[i] = surface;
            }
        }
        let mut faces: Vec<MeshFace> = (0..count.max(surfaces.len()))
            .map(|_| MeshFace {
                triangles: Vec::new(),
                area: 0.0,
                surface: None,
                round: None,
            })
            .collect();
        for (t, f) in of.iter().enumerate() {
            if let Some(face) = faces.get_mut(*f as usize) {
                face.triangles.push(t);
                face.area += mesh_tools::area(&mesh_tools::corners(mesh, t));
            }
        }
        // Round faces: their axis, radius (a cone's at its point) and
        // half angle, the part of the axis they stand on and the angles
        // their triangles cover.
        struct Turned {
            face: usize,
            axis: [f64; 3],
            origin: [f64; 3],
            radius: f64,
            angle: f64,
            along: (f64, f64),
            spans: Vec<(f64, f64)>,
            hollow: bool,
        }
        let mut turned: Vec<Turned> = Vec::new();
        for (i, face) in faces.iter_mut().enumerate() {
            let Some(surface) = surfaces.get(i) else {
                continue;
            };
            let normal = |t: usize| mesh_tools::area_normal(&mesh_tools::corners(mesh, t));
            let (origin, axis, radius, angle) = match *surface {
                SurfaceGeometry::Plane { normal: n, .. } => {
                    let out = face
                        .triangles
                        .iter()
                        .fold([0.0; 3], |sum, &t| add(sum, normal(t)));
                    if let Some(n) = unit(n) {
                        let n = if dot(n, out) < 0.0 { scale(n, -1.0) } else { n };
                        let (along, _) = crate::appearance::grain_axes(
                            face.triangles.iter().map(|&t| mesh_tools::corners(mesh, t)),
                        );
                        face.surface = Some(ReliefSurface::Plane { normal: n, along });
                    }
                    continue;
                }
                SurfaceGeometry::Cylinder {
                    origin,
                    axis,
                    radius,
                } => (origin, axis, radius, 0.0),
                SurfaceGeometry::Cone {
                    origin,
                    axis,
                    radius,
                    half_angle,
                } => (origin, axis, radius, half_angle),
                _ => continue,
            };
            let Some(way) = unit(axis) else {
                continue;
            };
            let axis = one_way(way);
            let angle = if dot(axis, way) < 0.0 { -angle } else { angle };
            // The axis' point nearest to the design's origin, and the
            // radius there.
            let base = sub(origin, scale(axis, dot(origin, axis)));
            let radius_there = radius - dot(origin, axis) * angle.tan();
            let (x, y) = round_axes(axis);
            let mut spans = Vec::with_capacity(face.triangles.len());
            let mut along = (f64::INFINITY, f64::NEG_INFINITY);
            let mut outward = 0.0;
            for &t in &face.triangles {
                let corners = mesh_tools::corners(mesh, t);
                let at = corners.map(|p| {
                    let d = sub(p, base);
                    (dot(d, x), dot(d, y))
                });
                let first = at[0].1.atan2(at[0].0);
                let mut low = 0.0f64;
                let mut high = 0.0f64;
                for (a, b) in &at[1..] {
                    let mut step = b.atan2(*a) - first;
                    step -= std::f64::consts::TAU * (step / std::f64::consts::TAU).round();
                    low = low.min(step);
                    high = high.max(step);
                }
                spans.push((first + low, high - low));
                for p in &corners {
                    let z = dot(*p, axis);
                    along = (along.0.min(z), along.1.max(z));
                }
                let middle = sub(mesh_tools::centroid(&corners), base);
                let out = sub(middle, scale(axis, dot(middle, axis)));
                outward += dot(normal(t), out);
            }
            if spans.is_empty() {
                continue;
            }
            let hollow = outward < 0.0;
            if matches!(surface, SurfaceGeometry::Cylinder { .. }) && radius > 0.0 {
                face.surface = Some(ReliefSurface::Cylinder {
                    origin: base,
                    axis,
                    radius,
                    hollow,
                });
            }
            turned.push(Turned {
                face: i,
                axis,
                origin: base,
                radius: radius_there,
                angle,
                along,
                spans,
                hollow,
            });
        }
        // The faces of one round surface that stand beside each other (a
        // bore split along its axis) go round together.
        let mut group: Vec<usize> = (0..turned.len()).collect();
        for i in 0..turned.len() {
            for j in 0..i {
                let (a, b) = (&turned[i], &turned[j]);
                let same = a.hollow == b.hollow
                    && (a.radius - b.radius).abs() <= SAME
                    && (a.angle - b.angle).abs() <= SAME
                    && mitcad_vec3::norm(sub(a.axis, b.axis)) <= SAME
                    && mitcad_vec3::norm(sub(a.origin, b.origin)) <= SAME
                    && a.along.0.max(b.along.0) < a.along.1.min(b.along.1) - SAME;
                if same && group[i] != group[j] {
                    let (from, to) = (group[i].max(group[j]), group[i].min(group[j]));
                    for g in &mut group {
                        if *g == from {
                            *g = to;
                        }
                    }
                }
            }
        }
        let mut spans: BTreeMap<usize, Vec<(f64, f64)>> = BTreeMap::new();
        for (g, t) in group.iter().zip(&turned) {
            spans.entry(*g).or_default().extend(&t.spans);
        }
        let gaps: BTreeMap<usize, Option<(f64, f64)>> = spans
            .iter()
            .map(|(g, spans)| (*g, greatest_gap(spans)))
            .collect();
        for (g, t) in group.iter().zip(&turned) {
            let covered = covered_turn(&spans[g]);
            let (start, _) = gaps[g].unwrap_or((0.0, 0.0));
            faces[t.face].round = Some(Round {
                turn: if gaps[g].is_none() {
                    std::f64::consts::TAU
                } else {
                    covered
                },
                start,
                hollow: t.hollow,
            });
        }
        Ok(faces)
    }

    /// The path of the placement whose grain the relief takes: the body's
    /// first shown one, else its first.
    fn print_placement(&self, uid: BodyUid) -> (Vec<OccurrenceUid>, Transform) {
        let instances = self.instances();
        let mine = || instances.iter().filter(|i| i.body == uid);
        mine()
            .find(|i| i.visible)
            .or_else(|| mine().next())
            .map_or((Vec::new(), Transform::IDENTITY), |i| {
                (i.path.clone(), i.transform)
            })
    }

    /// Down onto the bed in a body's coordinates: by its print orientation,
    /// else the design's −Z where it is placed.
    fn down_in(&self, uid: BodyUid) -> [f64; 3] {
        match self.print_bed_down(uid) {
            Some(Ok(bed)) => bed.down,
            _ => down_through(&self.print_placement(uid).1),
        }
    }

    /// The faces of a body that lie on the print bed with `down` down: the
    /// planes at its lowest point that face down.
    fn on_bed_faces(mesh: &TriangleMesh, faces: &[MeshFace], down: [f64; 3]) -> BTreeSet<usize> {
        let lowest = mesh
            .triangles
            .iter()
            .flatten()
            .map(|&v| dot(mesh.vertices[v as usize], down))
            .fold(f64::NEG_INFINITY, f64::max);
        faces
            .iter()
            .enumerate()
            .filter(|(_, face)| match face.surface {
                Some(ReliefSurface::Plane { normal, .. }) => {
                    dot(normal, down) > 1.0 - FLAT
                        && face.triangles.first().is_some_and(|&t| {
                            let p = mesh_tools::corners(mesh, t)[0];
                            dot(p, down) > lowest - ON_BED
                        })
                }
                _ => false,
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// The appearance each face of a body shows: its own, else the body's;
    /// `look` the picked faces' instead, when asked about.
    fn shown_appearances(
        &self,
        uid: BodyUid,
        count: usize,
        look: Option<(&Appearance, &[bool])>,
    ) -> Vec<Option<&Appearance>> {
        let body = self
            .body_look(uid, Some(&self.print_placement(uid).0))
            .and_then(|id| self.appearance(id));
        let mut shown = vec![body; count];
        for (id, indices) in self.face_appearance_indices(uid) {
            if let Some(own) = self.appearance(&id) {
                for i in indices {
                    if let Some(face) = shown.get_mut(i) {
                        *face = Some(own);
                    }
                }
            }
        }
        if let Some((look, picked)) = look {
            for (face, picked) in shown.iter_mut().zip(picked) {
                if *picked {
                    *face = self.appearance(&look.id);
                }
            }
        }
        shown
    }

    /// Which faces have relief by `on`, and why the others have none; the
    /// kinds of each face, those the geometry shows too. `crests`: where the
    /// faces are a modelled thread's crests.
    #[allow(clippy::too_many_arguments)]
    fn relief_faces(
        &self,
        uid: BodyUid,
        on: &PrintAppearanceFaces,
        mesh: &TriangleMesh,
        faces: &[MeshFace],
        crests: &ThreadCrests,
        shown: &[Option<&Appearance>],
        down: [f64; 3],
    ) -> (Vec<Option<NoRelief>>, Vec<BTreeSet<PrintSmooth>>) {
        let bed = Self::on_bed_faces(mesh, faces, down);
        // The print bed face itself, also where another part of the body
        // reaches lower.
        let picked_bed: BTreeSet<usize> = self
            .print_bed_face(uid)
            .map(|bed| bed.faces)
            .unwrap_or_default()
            .iter()
            .flat_map(|face| on.with_name(face))
            .collect();
        let mut kinds = on.kinds.clone();
        kinds.resize(faces.len(), BTreeSet::new());
        for face in &crests.whole {
            kinds[*face as usize].insert(PrintSmooth::Threads);
        }
        let states = faces
            .iter()
            .enumerate()
            .map(|(i, face)| {
                if face
                    .round
                    .is_some_and(|r| r.hollow && r.turn >= std::f64::consts::PI - TURN)
                {
                    kinds[i].insert(PrintSmooth::Holes);
                }
                if bed.contains(&i) || picked_bed.contains(&i) {
                    kinds[i].insert(PrintSmooth::PrintBedFace);
                }
                if !on.picked.get(i).copied().unwrap_or(false) {
                    Some(NoRelief::NotPicked)
                } else if !kinds[i].is_disjoint(&on.setting.exclude) {
                    Some(NoRelief::LeftOut)
                } else if face.surface.is_none() {
                    Some(NoRelief::Curved)
                } else if height_map(shown.get(i).copied().flatten()).is_none() {
                    Some(NoRelief::NoImage)
                } else {
                    None
                }
            })
            .collect();
        (states, kinds)
    }

    /// Where the faces of a body's mesh are the crests of modelled threads,
    /// which have the name of the face the thread is cut into (mitcad#6749).
    fn crests_on(
        on: &PrintAppearanceFaces,
        mesh: &TriangleMesh,
        of: &[u32],
        faces: &[MeshFace],
    ) -> ThreadCrests {
        let grooves: Vec<bool> = faces
            .iter()
            .enumerate()
            .map(|(i, face)| face.surface.is_none() && is_thread(&on.kinds, i))
            .collect();
        thread_crests(mesh, of, &round_faces(faces, &on.kinds), &grooves)
    }

    /// The mesh with the crests on faces with relief (`states`) apart, which
    /// then have none; None where there are no such crests or threads have
    /// relief too.
    fn crests_apart(
        on: &PrintAppearanceFaces,
        mesh: &TriangleMesh,
        of: &[u32],
        faces: &[MeshFace],
        crests: &ThreadCrests,
        states: &[Option<NoRelief>],
    ) -> Option<CutCrests> {
        if !on.setting.exclude.contains(&PrintSmooth::Threads) {
            return None;
        }
        let parts: BTreeMap<u32, Vec<(f64, f64)>> = crests
            .parts
            .iter()
            .filter(|(face, _)| states[**face as usize].is_none())
            .map(|(face, threads)| (*face, threads.clone()))
            .collect();
        (!parts.is_empty()).then(|| {
            let round = round_faces(faces, &on.kinds);
            cut_crests(mesh, of, &round, &parts, faces.len() as u32)
        })
    }

    /// The height functions of the faces with relief, and the faces whose
    /// image is flat.
    #[allow(clippy::too_many_arguments)]
    fn relief_heights(
        &self,
        uid: BodyUid,
        setting: &PrintAppearance,
        detail: f64,
        mesh: &TriangleMesh,
        faces: &[MeshFace],
        states: &[Option<NoRelief>],
        shown: &[Option<&Appearance>],
        folder: Option<&Path>,
    ) -> Result<(BTreeMap<u32, ReliefFace<'static>>, Vec<usize>), ModelError> {
        let path = self.print_placement(uid).0;
        let path: Vec<String> = path.iter().map(ToString::to_string).collect();
        let offset = crate::appearance::grain_offset(&crate::appearance::grain_key(
            &uid.to_string(),
            &path.join("/"),
        ));
        let grain = self.body_grain(uid);
        // Where images around an axis lie (mitcad#8222), when a face has
        // one.
        let around = |look: &Option<&Appearance>| {
            height_map(*look).is_some_and(|t| t.projection == Projection::Rings)
        };
        let rings = if shown.iter().any(around) {
            let triangles: Vec<Vec<_>> = faces
                .iter()
                .map(|face| {
                    let corners = |&t| mesh_tools::corners(mesh, t);
                    face.triangles.iter().map(corners).collect()
                })
                .collect();
            crate::appearance::ring_faces(&triangles, grain)
        } else {
            Vec::new()
        };
        // Paths are relative to the design's folder, which the document
        // knows once it is saved or opened.
        let own_folder = self.source_directory();
        let folder = folder.or(own_folder.as_deref());
        let mut images: BTreeMap<&str, Option<Arc<Heights>>> = BTreeMap::new();
        let mut out = BTreeMap::new();
        let mut flat = Vec::new();
        for (i, face) in faces.iter().enumerate() {
            if states[i].is_some() || face.triangles.is_empty() {
                continue;
            }
            let (Some(surface), Some(appearance)) = (face.surface, shown[i]) else {
                continue;
            };
            let Some(texture) = height_map(Some(appearance)) else {
                continue;
            };
            let image = match images.get(appearance.id.as_str()) {
                Some(image) => image.clone(),
                None => {
                    let image = heights(texture, folder, detail).map_err(|why| {
                        invalid(format!(
                            "the height image of {} cannot be read: {why}",
                            if appearance.name.is_empty() {
                                &appearance.id
                            } else {
                                &appearance.name
                            }
                        ))
                    })?;
                    let image = image.map(Arc::new);
                    images.insert(&appearance.id, image.clone());
                    image
                }
            };
            let Some(image) = image else {
                flat.push(i);
                continue;
            };
            let axes = crate::appearance::grain_axes_along(
                face.triangles.iter().map(|&t| mesh_tools::corners(mesh, t)),
                grain,
            );
            let depth = setting.depth;
            // The images stay out of it: only the placing's numbers.
            let texture = Texture {
                size: texture.size,
                rotation: texture.rotation,
                projection: texture.projection,
                ..Texture::default()
            };
            if texture.projection == Projection::Rings {
                let ring = rings[i];
                let height = Box::new(move |p: [f64; 3]| {
                    let at = ring.point(p, texture.size[0]);
                    depth * image.at(super::usdz::repeats_at(&texture, at))
                });
                out.insert(i as u32, ReliefFace { surface, height });
                continue;
            }
            let height: Box<dyn Fn([f64; 3]) -> f64> = match surface {
                ReliefSurface::Plane { normal, .. } => Box::new(move |p| {
                    let at = super::usdz::projected(&texture, p, normal, Some(&axes), offset);
                    depth * image.at(super::usdz::repeats_at(&texture, at))
                }),
                ReliefSurface::Cylinder {
                    origin,
                    axis,
                    radius,
                    hollow,
                } => {
                    let round = face.round.unwrap_or(Round {
                        turn: std::f64::consts::TAU,
                        start: 0.0,
                        hollow,
                    });
                    let along =
                        texture.projection == Projection::Grain && dot(axes.0, axis).abs() > 0.7;
                    let unrolled = Unrolled::new(&texture, radius, round, along);
                    let (x, y) = round_axes(axis);
                    Box::new(move |p| {
                        let d = sub(p, origin);
                        let angle = dot(d, y).atan2(dot(d, x));
                        depth * image.at(unrolled.at(angle, dot(p, axis)))
                    })
                }
            };
            out.insert(i as u32, ReliefFace { surface, height });
        }
        Ok((out, flat))
    }

    /// A body's mesh for a 3D print with the relief of its print
    /// appearance, and each triangle's face; None for a body without one.
    /// `mesh` is the kernel's with its triangles' faces, which the smooth
    /// faces keep; `down` how the export lays the body on the bed (its
    /// coordinates; as it is printed by itself when None). A result that is
    /// open or crosses itself is an error.
    pub(super) fn print_relief(
        &self,
        body: &BodyView<'_, K::Shape>,
        mesh: &TriangleMesh,
        of: &[u32],
        textures: Textures<'_>,
        down: Option<[f64; 3]>,
        warnings: &mut Vec<String>,
    ) -> Result<Option<(TriangleMesh, Vec<u32>)>, ModelError> {
        let Some((setting, inherited)) = self.print_appearance(body.uid) else {
            return Ok(None);
        };
        let on = self.print_appearance_faces(body.uid, setting, inherited)?;
        let faces = self.mesh_faces(body.shape, mesh, of, on.picked.len())?;
        let shown = self.shown_appearances(body.uid, faces.len(), None);
        let down = down.unwrap_or_else(|| self.down_in(body.uid));
        let crests = Self::crests_on(&on, mesh, of, &faces);
        let (states, _) = self.relief_faces(body.uid, &on, mesh, &faces, &crests, &shown, down);
        if states.contains(&Some(NoRelief::NoImage)) {
            warnings.push(format!(
                "{}: an appearance without a height image prints smooth",
                body.name
            ));
        }
        let (heights, flat) = self.relief_heights(
            body.uid,
            setting,
            setting.detail,
            mesh,
            &faces,
            &states,
            &shown,
            textures.folder,
        )?;
        if !flat.is_empty() {
            warnings.push(format!(
                "{}: an appearance whose height image is flat prints smooth",
                body.name
            ));
        }
        if heights.is_empty() {
            return Ok(None);
        }
        let apart = Self::crests_apart(&on, mesh, of, &faces, &crests, &states);
        let (mesh, of) = apart
            .as_ref()
            .map_or((mesh, of), |cut| (&cut.mesh, &cut.faces[..]));
        let mut made = self.made_relief(
            &body.name,
            mesh,
            of,
            &heights,
            setting.detail,
            setting.depth,
        )?;
        self.printable_relief(&body.name, &made.0)?;
        // The crests under their face's number again.
        for face in &mut made.1 {
            let part = (*face as usize).checked_sub(faces.len());
            if let (Some(k), Some(cut)) = (part, &apart) {
                *face = cut.of[k];
            }
        }
        Ok(Some(made))
    }

    /// Whether a body's mesh with the relief can be printed: closed and
    /// not through itself; a refusal in words.
    fn printable_relief(&self, name: &str, made: &TriangleMesh) -> Result<(), ModelError> {
        self.export_stopped()?;
        let joined = mesh_tools::joined(made);
        self.export_stopped()?;
        if !check::openings(&joined).closed() {
            return Err(invalid(format!(
                "{name} would not be closed with its print appearance: leave out the faces where \
                 its surface is open, or send it without Print Textures"
            )));
        }
        self.export_stopped()?;
        let stopped = || self.export_stopped().is_err();
        let Some(crossings) = check::crossings_until(&joined, &stopped) else {
            self.export_stopped()?;
            return Err(ModelError::Cancelled);
        };
        if crossings.pairs > 0 {
            return Err(invalid(format!(
                "the relief of {name} would run into itself: choose a smaller Depth, or leave out \
                 the faces that stand close to each other"
            )));
        }
        Ok(())
    }

    /// The relief's triangles, a refusal in words.
    fn made_relief(
        &self,
        name: &str,
        mesh: &TriangleMesh,
        of: &[u32],
        heights: &BTreeMap<u32, ReliefFace<'_>>,
        detail: f64,
        depth: f64,
    ) -> Result<(TriangleMesh, Vec<u32>), ModelError> {
        relief(mesh, of, heights, detail, depth, &|| {
            self.export_stopped().is_err()
        })
        .map_err(|e| match e {
            ReliefError::TooMany(most) => invalid(format!(
                "the print appearance of {name} would make more than {} million triangles: choose \
                 a larger Detail",
                most / 1_000_000
            )),
            ReliefError::Stopped => match self.export_stopped() {
                Err(why) => why,
                Ok(()) => ModelError::Cancelled,
            },
        })
    }

    /// What `setting` (the body's own when None; no relief yet without one)
    /// does on each face of a body (the `print_appearance` query), its picked
    /// faces in the appearance `look` when given. With
    /// `most` above 0 the body's mesh with the relief too, made coarser
    /// than the setting's detail where the faces would get more than `most`
    /// triangles. With `check` the relief is also made at the setting's own
    /// detail, as a print export makes it, and refused as there when it
    /// cannot be printed.
    pub fn print_appearance_report(
        &self,
        uid: BodyUid,
        setting: Option<&PrintAppearance>,
        look: Option<&str>,
        folder: Option<&Path>,
        most: usize,
        check: bool,
    ) -> Result<PrintAppearanceReport, ModelError> {
        let look = look
            .map(|id| {
                self.appearance(id)
                    .ok_or_else(|| invalid(format!("there is no appearance {id}")))
            })
            .transpose()?;
        let bodies = self.bodies();
        let body = bodies
            .iter()
            .find(|b| b.uid == uid)
            .ok_or_else(|| invalid(format!("body {uid} does not exist at the timeline marker")))?;
        let none = PrintAppearance::default();
        let (setting, inherited) = match (setting, self.print_appearance(uid)) {
            (Some(asked), _) => (asked, false),
            (None, Some(own)) => own,
            (None, None) => (&none, false),
        };
        let on = self.print_appearance_faces(uid, setting, inherited)?;
        let tolerance = super::Refinement::default().tolerance();
        let faced = self
            .kernel()
            .triangle_mesh_faces(body.shape, &tolerance)
            .map_err(|e| invalid(super::body_failure(&body.name, uid, &e)))?;
        let (mesh, of) = (faced.mesh, faced.faces);
        let faces = self.mesh_faces(body.shape, &mesh, &of, on.picked.len())?;
        let shown = self.shown_appearances(uid, faces.len(), look.map(|l| (l, &on.picked[..])));
        let down = self.down_in(uid);
        let crests = Self::crests_on(&on, &mesh, &of, &faces);
        let (states, kinds) = self.relief_faces(uid, &on, &mesh, &faces, &crests, &shown, down);
        let mut counts: BTreeMap<PrintSmooth, usize> = BTreeMap::new();
        let mut without_image = BTreeSet::new();
        let mut amounts = BTreeMap::new();
        for (i, state) in states.iter().enumerate() {
            if *state == Some(NoRelief::NotPicked) {
                continue;
            }
            for kind in &kinds[i] {
                *counts.entry(*kind).or_default() += 1;
            }
            // (Its plain rest is another matter.)
            if crests.parts.contains_key(&(i as u32)) {
                *counts.entry(PrintSmooth::Threads).or_default() += 1;
            }
            match shown[i] {
                Some(look) => match look.texture.as_ref().and_then(|t| t.displacement.as_ref()) {
                    Some(map) => {
                        amounts.insert(look.id.clone(), map.displacement_amount());
                    }
                    None => {
                        without_image.insert(look.id.clone());
                    }
                },
                None => {
                    without_image.insert(String::new());
                }
            }
        }
        let apart = Self::crests_apart(&on, &mesh, &of, &faces, &crests, &states);
        let (cut_area, cut_triangles) = apart
            .as_ref()
            .map_or((0.0, 0), |cut| (cut.area, cut.triangles));
        let area = faces
            .iter()
            .zip(&states)
            .filter(|(_, state)| state.is_none())
            .map(|(face, _)| face.area)
            .sum::<f64>()
            - cut_area;
        let smooth: usize = faces
            .iter()
            .zip(&states)
            .filter(|(_, state)| state.is_some())
            .map(|(face, _)| face.triangles.len())
            .sum::<usize>()
            + cut_triangles;
        let triangles = smooth + triangles_for(area, setting.detail).round() as usize;
        let mut report = PrintAppearanceReport {
            setting: on.setting.clone(),
            named: on.named(),
            faces: states,
            kinds: counts,
            without_image,
            flat_images: BTreeSet::new(),
            amounts,
            colors: shown
                .iter()
                .map(|look| match look {
                    Some(look) => look.display_color(),
                    None => self
                        .imported_color(uid)
                        .unwrap_or_else(|| Appearance::default().display_color()),
                })
                .collect(),
            triangles,
            mesh: TriangleMesh::default(),
            triangle_faces: Vec::new(),
            crests: Vec::new(),
            shown_detail: setting.detail,
        };
        let (relief_mesh, relief_of) = apart
            .as_ref()
            .map_or((&mesh, &of[..]), |cut| (&cut.mesh, &cut.faces[..]));
        if check && setting.is_on() {
            let (heights, _) = self.relief_heights(
                uid,
                setting,
                setting.detail,
                &mesh,
                &faces,
                &report.faces,
                &shown,
                folder,
            )?;
            if !heights.is_empty() {
                let made = self.made_relief(
                    &body.name,
                    relief_mesh,
                    relief_of,
                    &heights,
                    setting.detail,
                    setting.depth,
                )?;
                self.printable_relief(&body.name, &made.0)?;
            }
        }
        if most > 0 {
            let most = most.min(MOST_TRIANGLES);
            if area > 0.0 {
                report.shown_detail = setting.detail.max((2.0 * area / most as f64).sqrt());
            }
            let (heights, flat) = self.relief_heights(
                uid,
                setting,
                report.shown_detail,
                &mesh,
                &faces,
                &report.faces,
                &shown,
                folder,
            )?;
            for face in flat {
                report.faces[face] = Some(NoRelief::Flat);
                if let Some(look) = shown[face] {
                    report.flat_images.insert(look.id.clone());
                }
            }
            if heights.is_empty() {
                (report.mesh, report.triangle_faces) = (mesh, of);
            } else {
                (report.mesh, report.triangle_faces) = self.made_relief(
                    &body.name,
                    relief_mesh,
                    relief_of,
                    &heights,
                    report.shown_detail,
                    setting.depth,
                )?;
                report.crests = apart.map(|cut| cut.of).unwrap_or_default();
            }
        }
        Ok(report)
    }
}

/// The texture of an appearance that has a height image.
fn height_map(appearance: Option<&Appearance>) -> Option<&Texture> {
    appearance?
        .texture
        .as_ref()
        .filter(|t| t.displacement.is_some())
}

/// Down (the design's −Z) in the coordinates of a body placed by
/// `placement`.
pub(super) fn down_through(placement: &Transform) -> [f64; 3] {
    unit(scale(placement.linear[2], -1.0)).unwrap_or([0.0, 0.0, -1.0])
}

/// How much of the turn the spans cover together (radians).
fn covered_turn(spans: &[(f64, f64)]) -> f64 {
    use std::f64::consts::TAU;
    let mut sorted: Vec<(f64, f64)> = spans
        .iter()
        .flat_map(|(start, length)| {
            let start = start.rem_euclid(TAU);
            let end = start + length;
            // One over the turn's end as its two parts.
            [
                Some((start, end.min(TAU))),
                (end > TAU).then_some((0.0, end - TAU)),
            ]
        })
        .flatten()
        .collect();
    sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut covered = 0.0;
    let mut reach = 0.0f64;
    for (start, end) in sorted {
        covered += (end - start.max(reach)).max(0.0);
        reach = reach.max(end);
    }
    covered
}

/// A texture round a cylinder: its coordinates' change per mm round the
/// axis and along it.
struct Unrolled {
    radius: f64,
    start: f64,
    way: f64,
    round: [f64; 2],
    along: [f64; 2],
}

impl Unrolled {
    /// `along`: the image's width runs along the axis instead of round it.
    fn new(texture: &Texture, radius: f64, round: Round, along: bool) -> Self {
        let (around, beside) = if along {
            ([0.0, -1.0], [1.0, 0.0])
        } else {
            ([1.0, 0.0], [0.0, 1.0])
        };
        let mut per_round = super::usdz::repeats_at(texture, around);
        let full = round.turn >= std::f64::consts::TAU - TURN;
        if full {
            // Whole repeats of both of the image's directions in a turn.
            let length = std::f64::consts::TAU * radius;
            let turns = per_round.map(|r| r * length);
            let mut whole = turns.map(f64::round);
            if whole == [0.0, 0.0] {
                let k = usize::from(turns[1].abs() > turns[0].abs());
                whole[k] = if turns[k] < 0.0 { -1.0 } else { 1.0 };
            }
            per_round = whole.map(|n| n / length);
        }
        Self {
            radius,
            start: if full { 0.0 } else { round.start },
            // Seen from inside a bore the turn runs the other way.
            way: if round.hollow { -1.0 } else { 1.0 },
            round: per_round,
            along: super::usdz::repeats_at(texture, beside),
        }
    }

    fn at(&self, angle: f64, along: f64) -> [f64; 2] {
        // A hair before the start is the start, not a whole turn on.
        let turned = (angle - self.start + TURN).rem_euclid(std::f64::consts::TAU) - TURN;
        let round = self.way * turned * self.radius;
        std::array::from_fn(|k| self.round[k] * round + self.along[k] * along)
    }
}

#[cfg(test)]
#[path = "print_textures_tests.rs"]
mod print_textures_tests;
