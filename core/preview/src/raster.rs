// SPDX-License-Identifier: MIT
//! A software rasterizer for preview images (mitcad#1486): the bodies'
//! display meshes shaded with their colours and a key light as the 3D view
//! lights them, their face boundaries and silhouettes drawn over them, on
//! the view's background.
//!
//! - Triangles are filled on a fixed-point grid (1/256 pixel) with exact
//!   integer edge functions and a top-left rule, so neighbouring triangles
//!   leave no cracks and no pixel twice; depth is the reciprocal of the
//!   distance (perspective) or the normalised distance (orthographic), with
//!   colours interpolated perspective-correct (Gouraud shading).
//! - Solids are culled where they face away (their triangles turn
//!   counter-clockwise seen from outside); sheets are drawn from both sides.
//! - Edges are a mesh's face boundaries (a triangle side only one triangle
//!   of its face has, compared by position, so a periodic face's seam is
//!   none) and, per view, its silhouettes (a side between a triangle facing
//!   the eye and one facing away); a mesh body also has its sharp sides.
//!   As the 3D view (mitcad#1773): pieces of one face on one surface
//!   (`Mesh::face_surfaces`) are taken as one face, so the side between
//!   them is no edge, and a side within one surface whose two triangles
//!   have their own corners there (a seam's two copies, two pieces' meshes)
//!   is an edge only where their normals part by more than
//!   [`SEAM_CREASE_RADIANS`] at both its ends: a crease (a teardrop's tip).
//!   They are drawn against the faces' depth with the slack of the faces'
//!   slope over two samples, so that an edge on its own faces shows and one
//!   behind other faces does not.
//! - Pictures of at most [`SUPERSAMPLE_PIXELS`] pixels are drawn at twice
//!   the size and averaged, which smooths the edges.
//! - Transparent bodies are blended over the rest without writing depth; on
//!   a transparent background they keep their colour, at their own cover.
//! - A section's cut and caps and highlighted edges (mitcad#1487): `cut`.
//! - An overlay's triangles (mitcad#1488) are drawn flat after the opaque
//!   bodies, a little off their surface, without changing their depth.
//! - Images (mitcad#7204: image references and decals) are blended over the
//!   finished bodies and edges, behind what lies in front of them: `images`.
//! - Triangles and edges are clipped in the camera's frame, before they are
//!   projected, to what is drawn (mitcad#1606): in front of the near plane
//!   (perspective) and inside the picture widened by `GUARD_BAND`. So a
//!   side that runs far past the picture, or ends just in front of the
//!   eye, is drawn along its true line, and an edge's stamps are counted
//!   on the part in the picture.
//!
//! One thread, a fixed order: the same input gives the same pixels.

use std::collections::{HashMap, HashSet};

use mitcad_vec3::{Vec3, add, cross, dot, norm, scale, sub, unit};

use crate::args::Background;
use crate::camera::{Camera, Projection};

// model_render's overlay drawn over the bodies (mitcad#1488).
mod overlay;

// Image references and decals (mitcad#7204).
mod images;
#[cfg(test)]
mod images_tests;
pub use images::{ImageMesh, Texture};

/// The largest picture (pixels) drawn with 2x2 samples a pixel.
pub const SUPERSAMPLE_PIXELS: u64 = 2_100_000;
/// The view's default background, top and bottom (sRGB).
pub const THEME_TOP: [u8; 3] = [247, 248, 250];
pub const THEME_BOTTOM: [u8; 3] = [223, 227, 234];
/// A body without an appearance (the view's `Body` colour role, sRGB).
pub const BODY_COLOR: [f64; 3] = [0.8543, 0.8756, 0.9063];
/// Edges (the view's `Edge` colour role, sRGB).
pub const EDGE_COLOR: [u8; 3] = [97, 101, 108];

/// Ambient light, the key light's diffuse and specular parts, as the
/// view's ambient light (0.35) and its directional light from the upper
/// left of the camera.
const AMBIENT: f64 = 0.35;
const DIFFUSE: f64 = 0.75;
const SPECULAR: f64 = 0.12;
const SHININESS: i32 = 32;
/// The key light's direction in the camera's frame (right, up, forward):
/// it shines right, down and away from the eye.
const LIGHT: [f64; 3] = [0.3, -0.5, 1.0];
/// A transparent body's opacity.
const TRANSPARENT_OPACITY: f64 = 0.25;
/// The sharp sides of a mesh body: facets turning by more than this.
const SHARP_DEGREES: f64 = 40.0;
/// A side within one surface is drawn where the surface's normals on its
/// two sides part by more than this (mitcad#1773): the 3D view's tolerance
/// of smooth seams (`smooth_seams.hpp`, `kSmoothSeamAngle`).
pub const SEAM_CREASE_RADIANS: f64 = 1.0e-2;
/// Subpixel steps of the fill grid.
const SUB: i64 = 256;
/// How far past the picture's sides triangles and edges are clipped,
/// samples (mitcad#1606): wider than the widest line's reach, so that a
/// line's stamps reach the picture's border, and a triangle's cut sides,
/// which may round apart from a neighbour's, lie outside the picture.
const GUARD_BAND: f64 = 16.0;

/// One body as placed, in the design's coordinates.
#[derive(Debug, Clone, Default)]
pub struct Mesh {
    pub vertices: Vec<Vec3>,
    /// A unit normal per vertex, out of the body.
    pub normals: Vec<Vec3>,
    /// Counter-clockwise seen from outside, face by face.
    pub triangles: Vec<[u32; 3]>,
    /// Each face's number of triangles, in order.
    pub face_triangles: Vec<u32>,
    /// Each face's surface (mitcad#1773): faces with the same number are
    /// pieces of one face on one surface, their meshes taken as one face's
    /// for the edges. Empty (or shorter than the faces): each face its own.
    pub face_surfaces: Vec<u32>,
    /// Each face's colour (sRGB, 0 to 1).
    pub face_colors: Vec<[f64; 3]>,
    /// The edges' colour (sRGB).
    pub edge_color: [u8; 3],
    /// Drawn faintly over the rest.
    pub transparent: bool,
    /// A sheet: seen from both sides, nothing culled.
    pub double_sided: bool,
    /// A mesh body: facets, with its sharp sides as edges.
    pub faceted: bool,
    /// Its cut faces' colour under a section (mitcad#1487); None: its
    /// first face's.
    pub cap_color: Option<[f64; 3]>,
    /// Absurdly far from what the picture shows (mitcad#7853): drawn where
    /// it is, but an orthographic picture's depths are not spread to it.
    /// Over 26 000 km they could not tell a near body's faces apart.
    pub apart: bool,
}

// A section and highlighted edges (mitcad#1487).
mod cut;
pub use cut::{ACCENT, ACCENT_RGB, Inspection};

// Sides that run far past the picture or close to the eye (mitcad#1606).
#[cfg(test)]
mod clip_tests;

// Transparent bodies on a transparent background (mitcad#7210).
#[cfg(test)]
mod blend_tests;

/// How a triangle's samples are written.
#[derive(Clone, Copy)]
enum Paint {
    /// Shaded, with depth.
    Opaque,
    /// Shaded and blended over, without depth.
    Blend,
    /// A solid's cut face seen through a section: flat, hatched.
    Cap { base: [u8; 3], line: [u8; 3] },
}

/// What is drawn.
#[derive(Debug, Clone, Default)]
pub struct Scene {
    pub meshes: Vec<Mesh>,
    /// Drawn flat over the opaque meshes (`model_render`'s overlay,
    /// mitcad#1488).
    pub overlays: Vec<crate::overlay::OverlayMesh>,
    /// Image references and decals (mitcad#7204), in the order they are
    /// laid over one another where they lie on one plane.
    pub images: Vec<ImageMesh>,
}

/// A side between two triangles of a face: a silhouette where one faces
/// the eye and the other does not.
pub(crate) struct Fold {
    a: Vec3,
    b: Vec3,
    first: u32,
    second: u32,
}

/// A mesh's edges, found once for every picture of it.
pub(crate) struct MeshEdges {
    pub(crate) segments: Vec<[Vec3; 2]>,
    pub(crate) folds: Vec<Fold>,
    /// Each triangle's normal by its corners (not unit).
    facets: Vec<Vec3>,
}

/// A scene with its edges found, for pictures from several cameras or at
/// several sizes.
pub struct Prepared<'a> {
    scene: &'a Scene,
    edges: Vec<MeshEdges>,
}

/// Finds the meshes' edges.
pub fn prepare(scene: &Scene) -> Prepared<'_> {
    Prepared {
        scene,
        edges: scene.meshes.iter().map(mesh_edges).collect(),
    }
}

/// A position on a fine grid, which equal points share.
type Key = [i64; 3];
type SideKey = (Key, Key);

/// The grid positions are compared on, millimetres: points of one mesh
/// that the mesher made from one point (a seam's two copies, a pole's)
/// can differ in their last bits.
const KEY_GRID: f64 = 1e-6;

fn key(p: Vec3) -> Key {
    p.map(|c| (c / KEY_GRID).round() as i64)
}

fn side_key(a: Vec3, b: Vec3) -> SideKey {
    let (ka, kb) = (key(a), key(b));
    if ka <= kb { (ka, kb) } else { (kb, ka) }
}

pub(crate) fn mesh_edges(mesh: &Mesh) -> MeshEdges {
    let vertex = |i: u32| mesh.vertices.get(i as usize).copied().unwrap_or([0.0; 3]);
    let facets: Vec<Vec3> = mesh
        .triangles
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(vertex);
            cross(sub(b, a), sub(c, a))
        })
        .collect();
    let mut segments = Vec::new();
    let mut folds = Vec::new();
    let mut drawn: HashSet<SideKey> = HashSet::new();
    let sharp = SHARP_DEGREES.to_radians().cos();
    // The faces' triangle ranges; what the counts leave is one more face.
    let mut ranges = Vec::with_capacity(mesh.face_triangles.len() + 1);
    let mut start = 0usize;
    for &count in &mesh.face_triangles {
        let end = (start + count as usize).min(mesh.triangles.len());
        ranges.push(start..end);
        start = end;
    }
    if start < mesh.triangles.len() {
        ranges.push(start..mesh.triangles.len());
    }
    // The ranges of each surface (pieces of one face together, in their
    // first face's order); a face without a surface number on its own.
    let mut surfaces: Vec<Vec<std::ops::Range<usize>>> = Vec::new();
    let mut surface_at: HashMap<u32, usize> = HashMap::new();
    for (face, range) in ranges.into_iter().enumerate() {
        match mesh.face_surfaces.get(face) {
            Some(&surface) => {
                let at = *surface_at.entry(surface).or_insert_with(|| {
                    surfaces.push(Vec::new());
                    surfaces.len() - 1
                });
                surfaces[at].push(range);
            }
            None => surfaces.push(vec![range]),
        }
    }
    let crease = SEAM_CREASE_RADIANS.cos();
    for surface in surfaces {
        // The sides of the surface's triangles in their order: the
        // triangles that have each (looked up by position, never iterated).
        let mut index: HashMap<SideKey, usize> = HashMap::new();
        let mut sides: Vec<(Vec3, Vec3, Vec<u32>)> = Vec::new();
        for t in surface.into_iter().flatten() {
            let corners = mesh.triangles[t].map(vertex);
            let keys = corners.map(key);
            if keys[0] == keys[1] || keys[1] == keys[2] || keys[2] == keys[0] {
                // A triangle with two corners at one point (at a pole):
                // no area, and its sides are others' sides.
                continue;
            }
            for k in 0..3 {
                let (a, b) = (corners[k], corners[(k + 1) % 3]);
                let found = *index.entry(side_key(a, b)).or_insert_with(|| {
                    sides.push((a, b, Vec::new()));
                    sides.len() - 1
                });
                sides[found].2.push(t as u32);
            }
        }
        let seam = seam_sides(&sides);
        for (i, (a, b, triangles)) in sides.into_iter().enumerate() {
            if seam[i] {
                continue;
            }
            let boundary = match triangles.as_slice() {
                [first, second] => {
                    let (n1, n2) = (facets[*first as usize], facets[*second as usize]);
                    let turned = if mesh.faceted {
                        norm(n1) > 0.0
                            && norm(n2) > 0.0
                            && dot(n1, n2) < sharp * norm(n1) * norm(n2)
                    } else {
                        seam_crease(mesh, *first, *second, a, b, crease)
                    };
                    // A sliver (a pole's triangle) has no side it faces:
                    // no silhouette.
                    let solid = |n: Vec3| {
                        let side = mitcad_vec3::distance(a, b);
                        norm(n) > 1e-9 * side * side
                    };
                    if !turned && solid(n1) && solid(n2) {
                        folds.push(Fold {
                            a,
                            b,
                            first: *first,
                            second: *second,
                        });
                    }
                    turned
                }
                _ => true,
            };
            if boundary && drawn.insert(side_key(a, b)) {
                segments.push([a, b]);
            }
        }
    }
    MeshEdges {
        segments,
        folds,
        facets,
    }
}

/// Whether the side from `a` to `b` between two triangles of one surface
/// is a crease (mitcad#1773): at both of its ends the triangles have
/// corners of their own (a seam's two copies, two pieces' meshes) whose
/// normals part by more than the angle whose cosine is `crease`. A side
/// whose triangles share their corners lies inside the surface's mesh.
fn seam_crease(mesh: &Mesh, first: u32, second: u32, a: Vec3, b: Vec3, crease: f64) -> bool {
    let corner = |t: u32, p: Vec3| -> Option<u32> {
        let at = key(p);
        mesh.triangles
            .get(t as usize)?
            .iter()
            .copied()
            .find(|&i| mesh.vertices.get(i as usize).is_some_and(|&v| key(v) == at))
    };
    let parted = |p: Vec3| -> bool {
        let (Some(i), Some(j)) = (corner(first, p), corner(second, p)) else {
            return false;
        };
        if i == j {
            return false;
        }
        let (Some(&n), Some(&m)) = (mesh.normals.get(i as usize), mesh.normals.get(j as usize))
        else {
            return false;
        };
        let length = norm(n) * norm(m);
        length > 0.0 && dot(n, m) < crease * length
    };
    parted(a) && parted(b)
}

/// The sides of one triangle that lie along another's of the same face,
/// overlapping, from a shared end: where the mesher cut a seam into
/// pieces of different lengths on its two copies (near a sphere's pole),
/// a T-junction inside the face, not its boundary.
fn seam_sides(sides: &[(Vec3, Vec3, Vec<u32>)]) -> Vec<bool> {
    let mut seam = vec![false; sides.len()];
    let open: Vec<usize> = (0..sides.len())
        .filter(|&i| sides[i].2.len() == 1)
        .collect();
    let mut at: HashMap<Key, Vec<usize>> = HashMap::new();
    for &i in &open {
        at.entry(key(sides[i].0)).or_default().push(i);
        at.entry(key(sides[i].1)).or_default().push(i);
    }
    // `p` strictly inside the segment from `s` to `e`, on it.
    let inside = |s: Vec3, e: Vec3, p: Vec3| {
        let along = sub(e, s);
        let length = norm(along);
        if length <= 0.0 {
            return false;
        }
        let t = dot(sub(p, s), along) / (length * length);
        let off = norm(sub(sub(p, s), scale(along, t)));
        t > 1e-6 && t < 1.0 - 1e-6 && off <= 1e-6 * length + KEY_GRID
    };
    for &i in &open {
        let (a, b, _) = &sides[i];
        for (shared, far) in [(*a, *b), (*b, *a)] {
            let Some(others) = at.get(&key(shared)) else {
                continue;
            };
            for &j in others {
                if j == i {
                    continue;
                }
                let (c, d, _) = &sides[j];
                let other = if key(*c) == key(shared) { *d } else { *c };
                if inside(shared, far, other) || inside(shared, other, far) {
                    seam[i] = true;
                    seam[j] = true;
                }
            }
        }
    }
    seam
}

/// How the picture is drawn besides the camera.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    pub background: Background,
    pub edges: bool,
}

/// A picture: `channels` bytes a pixel (3: RGB, 4: RGBA with a
/// transparent background), rows from the top.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub channels: usize,
    pub pixels: Vec<u8>,
    /// Triangles drawn (not culled) and edge segments drawn.
    pub triangles: usize,
    pub edges: usize,
}

/// The camera's frame and projection onto the sample grid.
struct Projector {
    eye: Vec3,
    right: Vec3,
    up: Vec3,
    forward: Vec3,
    perspective: bool,
    /// Samples per unit of x / z (perspective) or per millimetre.
    focal: f64,
    cx: f64,
    cy: f64,
    near: f64,
    /// The orthographic depth range.
    z0: f64,
    z1: f64,
    light: Vec3,
    half: Vec3,
    /// What is drawn, in the camera's frame ([`Projector::frustum`]).
    bounds: Vec<Bound>,
}

/// A half-space of the camera's frame: the points `c` with
/// `dot(normal, c) + offset <= 0`.
#[derive(Debug, Clone, Copy)]
struct Bound {
    normal: Vec3,
    offset: f64,
}

impl Bound {
    /// Positive outside.
    fn value(&self, c: Vec3) -> f64 {
        dot(self.normal, c) + self.offset
    }
}

/// The part of the segment from `a` to `b` (the camera's frame) inside
/// every bound, if any.
fn clip_segment(bounds: &[Bound], a: Vec3, b: Vec3) -> Option<(Vec3, Vec3)> {
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for bound in bounds {
        let (va, vb) = (bound.value(a), bound.value(b));
        match (va > 0.0, vb > 0.0) {
            (true, true) => return None,
            (true, false) => t0 = t0.max(va / (va - vb)),
            (false, true) => t1 = t1.min(va / (va - vb)),
            (false, false) => {}
        }
    }
    if t0 > t1 {
        return None;
    }
    let at = |t: f64| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t);
    Some((
        if t0 > 0.0 { at(t0) } else { a },
        if t1 < 1.0 { at(t1) } else { b },
    ))
}

impl Projector {
    fn camera(&self, p: Vec3) -> Vec3 {
        let q = sub(p, self.eye);
        [dot(q, self.right), dot(q, self.up), dot(q, self.forward)]
    }

    /// What is drawn, as half-spaces of the camera's frame: in front of
    /// the near plane (perspective) and inside the picture widened by
    /// `margin` samples on every side. A point's sample x is
    /// `cx + focal * c[0] / w` and its y `cy - focal * c[1] / w`, `w` its
    /// distance `c[2]` (perspective) or 1, so each side of the picture is
    /// a plane through the eye (perspective) or a plane along the line of
    /// sight (orthographic).
    fn frustum(&self, margin: f64) -> Vec<Bound> {
        // `focal * dot(axis, c) - limit * w <= 0`.
        let side = |axis: Vec3, limit: f64| {
            let normal = scale(axis, self.focal);
            if self.perspective {
                Bound {
                    normal: add(normal, [0.0, 0.0, -limit]),
                    offset: 0.0,
                }
            } else {
                Bound {
                    normal,
                    offset: -limit,
                }
            }
        };
        let (half_x, half_y) = (self.cx + margin, self.cy + margin);
        let mut bounds = Vec::with_capacity(5);
        if self.perspective {
            bounds.push(Bound {
                normal: [0.0, 0.0, -1.0],
                offset: self.near,
            });
        }
        bounds.push(side([1.0, 0.0, 0.0], half_x));
        bounds.push(side([-1.0, 0.0, 0.0], half_x));
        bounds.push(side([0.0, 1.0, 0.0], half_y));
        bounds.push(side([0.0, -1.0, 0.0], half_y));
        bounds
    }

    /// A segment (the design's coordinates) clipped to what is drawn and
    /// projected: its ends' sample coordinates and depth keys.
    fn segment(&self, a: Vec3, b: Vec3) -> Option<[(f64, f64, f64); 2]> {
        let (ca, cb) = clip_segment(&self.bounds, self.camera(a), self.camera(b))?;
        Some([self.screen(ca), self.screen(cb)])
    }

    /// Sample coordinates and depth key (larger: nearer) of a point in the
    /// camera's frame, in front of the eye (perspective). Not clamped: what
    /// is drawn is clipped to the bounds first.
    fn screen(&self, c: Vec3) -> (f64, f64, f64) {
        let (x, y, key) = if self.perspective {
            (
                c[0] * self.focal / c[2],
                c[1] * self.focal / c[2],
                self.near / c[2],
            )
        } else {
            (
                c[0] * self.focal,
                c[1] * self.focal,
                (self.z1 - c[2]) / (self.z1 - self.z0),
            )
        };
        (self.cx + x, self.cy - y, key)
    }

    /// Whether a triangle with this normal, at this corner, faces the eye.
    fn faces(&self, normal: Vec3, corner: Vec3) -> bool {
        if self.perspective {
            dot(normal, sub(corner, self.eye)) < 0.0
        } else {
            dot(normal, self.forward) < 0.0
        }
    }

    /// The light on a surface with this normal: what its colour (linear)
    /// is multiplied by, and what is added to it.
    fn lighting(&self, normal: Vec3) -> (f64, f64) {
        let diffuse = (-dot(normal, self.light)).max(0.0);
        let specular = dot(normal, self.half).max(0.0).powi(SHININESS);
        (AMBIENT + DIFFUSE * diffuse, SPECULAR * specular)
    }

    /// The shaded colour (sRGB, 0 to 1) of `base` with this normal.
    fn shade(&self, base: [f64; 3], normal: Vec3) -> [f64; 3] {
        lit(base, self.lighting(normal))
    }
}

/// The colour (sRGB, 0 to 1) of `base` under a light
/// ([`Projector::lighting`]).
fn lit(base: [f64; 3], (light, shine): (f64, f64)) -> [f64; 3] {
    base.map(|c| {
        let lit = srgb_to_linear(c) * light + shine;
        linear_to_srgb(lit.clamp(0.0, 1.0))
    })
}

/// An sRGB component (0 to 1) as linear light.
pub fn srgb_to_linear(c: f64) -> f64 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Linear light (0 to 1) as an sRGB component.
pub fn linear_to_srgb(c: f64) -> f64 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn byte(c: f64) -> u8 {
    (c.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// A vertex being drawn: its place in the camera's frame and its colour (or
/// the `N` values an image's sample is found from, `images`).
#[derive(Clone, Copy)]
struct Corner<const N: usize = 3> {
    c: Vec3,
    color: [f64; N],
}

fn lerp_corner<const N: usize>(a: Corner<N>, b: Corner<N>, t: f64) -> Corner<N> {
    Corner {
        c: [0, 1, 2].map(|i| a.c[i] + (b.c[i] - a.c[i]) * t),
        color: std::array::from_fn(|i| a.color[i] + (b.color[i] - a.color[i]) * t),
    }
}

/// The sample buffers.
struct Target {
    width: usize,
    height: usize,
    /// Red, green, blue (sRGB) and alpha (the sample's cover), the colours
    /// not multiplied by the alpha.
    color: Vec<[u8; 4]>,
    depth: Vec<f32>,
    slack: Vec<f32>,
    /// The sample shows a solid's cut face (mitcad#1487).
    cap: Vec<bool>,
    /// The depth of what is drawn over the bodies without changing `depth`:
    /// edges and the overlay (mitcad#7204). Empty unless an image is to be
    /// drawn behind them.
    cover: Vec<f32>,
    /// Samples a pixel along each side.
    samples: usize,
}

/// Draws the scene from the camera at `size` pixels.
pub fn render(prepared: &Prepared<'_>, camera: &Camera, size: [u32; 2], style: &Style) -> Picture {
    render_with(prepared, camera, size, style, &Inspection::default())
}

/// [`render`] with a section and highlighted edges (mitcad#1487).
pub fn render_with(
    prepared: &Prepared<'_>,
    camera: &Camera,
    size: [u32; 2],
    style: &Style,
    inspection: &Inspection,
) -> Picture {
    let [width, height] = size;
    let s: usize = if u64::from(width) * u64::from(height) <= SUPERSAMPLE_PIXELS {
        2
    } else {
        1
    };
    let (sw, sh) = (width as usize * s, height as usize * s);
    let projector = Projector::new(&prepared.scene.meshes, camera, sw, sh);
    let mut target = Target::new(sw, sh, s);
    fill_background(&mut target, style.background, s);
    if prepared.scene.images.iter().any(|image| !image.through) {
        target.cover = vec![f32::NEG_INFINITY; sw * sh];
    }
    let clip = inspection
        .section
        .map(|section| cut::Clip::new(section, &projector));
    let mut triangles = 0usize;
    for pass_transparent in [false, true] {
        if pass_transparent {
            overlay::draw(
                &mut target,
                &projector,
                &prepared.scene.overlays,
                clip.as_ref(),
            );
        }
        for mesh in &prepared.scene.meshes {
            if mesh.transparent == pass_transparent {
                triangles += draw_mesh(
                    &mut target,
                    &projector,
                    mesh,
                    pass_transparent,
                    clip.as_ref(),
                );
            }
        }
        // The caps onto the plane, before the transparent bodies and the
        // edges test the depth.
        if !pass_transparent && let Some(clip) = &clip {
            cut::settle_caps(&mut target, &projector, clip);
        }
    }
    // An edge on the kept side of a section, the part of it there.
    let kept = |a: Vec3, b: Vec3| match &clip {
        Some(clip) => cut::clip_segment(&clip.world, a, b),
        None => Some((a, b)),
    };
    let mut edges = 0usize;
    if style.edges {
        for (mesh, found) in prepared.scene.meshes.iter().zip(&prepared.edges) {
            let color = mesh.edge_color;
            for [a, b] in &found.segments {
                if let Some((a, b)) = kept(*a, *b) {
                    edges += usize::from(draw_line(&mut target, &projector, a, b, color, s));
                }
            }
            if let Some(clip) = &clip
                && !mesh.transparent
            {
                for [a, b] in cut::outline(&clip.world, mesh) {
                    edges += usize::from(draw_line(&mut target, &projector, a, b, color, s));
                }
            }
            let corner = |t: u32| {
                mesh.triangles
                    .get(t as usize)
                    .and_then(|t| mesh.vertices.get(t[0] as usize))
                    .copied()
                    .unwrap_or([0.0; 3])
            };
            for fold in &found.folds {
                let first = projector.faces(found.facets[fold.first as usize], corner(fold.first));
                let second =
                    projector.faces(found.facets[fold.second as usize], corner(fold.second));
                if first != second
                    && let Some((a, b)) = kept(fold.a, fold.b)
                {
                    edges += usize::from(draw_line(&mut target, &projector, a, b, color, s));
                }
            }
        }
    }
    // Image references and decals behind what lies in front of them, then
    // those drawn through the bodies (mitcad#7204).
    for through in [false, true] {
        images::draw(
            &mut target,
            &projector,
            prepared.scene,
            clip.as_ref(),
            through,
        );
    }
    for line in &inspection.accent_lines {
        for pair in line.windows(2) {
            cut::draw_on_top(&mut target, &projector, pair[0], pair[1], s);
        }
    }
    let transparent = style.background == Background::Transparent;
    let channels = if transparent { 4 } else { 3 };
    let pixels = downsample(&target, width as usize, height as usize, s, channels);
    Picture {
        width,
        height,
        channels,
        pixels,
        triangles,
        edges,
    }
}

impl Target {
    /// Empty buffers of `width` x `height` samples, `samples` a pixel
    /// along each side: no colour, nothing drawn in depth.
    fn new(width: usize, height: usize, samples: usize) -> Self {
        Self {
            width,
            height,
            color: vec![[0, 0, 0, 0]; width * height],
            depth: vec![f32::NEG_INFINITY; width * height],
            slack: vec![0.0; width * height],
            cap: vec![false; width * height],
            cover: Vec::new(),
            samples,
        }
    }
}

impl Projector {
    /// The camera's projection onto a grid of `sw` x `sh` samples; an
    /// orthographic depth spans the meshes that are not [`Mesh::apart`].
    fn new(meshes: &[Mesh], camera: &Camera, sw: usize, sh: usize) -> Self {
        let forward = camera.direction();
        let up = camera.up;
        let right = cross(forward, up);
        let distance = norm(sub(camera.target, camera.eye)).max(1e-9);
        let perspective = camera.projection == Projection::Perspective;
        let focal = if perspective {
            sh as f64 / 2.0 / (camera.fov.to_radians() / 2.0).tan()
        } else {
            sh as f64 / camera.height
        };
        let light = unit(add(
            add(scale(right, LIGHT[0]), scale(up, LIGHT[1])),
            scale(forward, LIGHT[2]),
        ))
        .unwrap_or(forward);
        // Halfway between the way to the light and the way to the eye.
        let half = unit(sub(scale(light, -1.0), forward)).unwrap_or(forward);
        let mut projector = Projector {
            eye: camera.eye,
            right,
            up,
            forward,
            perspective,
            focal,
            cx: sw as f64 / 2.0,
            cy: sh as f64 / 2.0,
            near: distance * 1e-3,
            z0: 0.0,
            z1: 1.0,
            light,
            half,
            bounds: Vec::new(),
        };
        if !perspective {
            let (mut z0, mut z1) = (f64::MAX, f64::MIN);
            for mesh in meshes.iter().filter(|mesh| !mesh.apart) {
                for &v in &mesh.vertices {
                    let z = dot(sub(v, camera.eye), forward);
                    z0 = z0.min(z);
                    z1 = z1.max(z);
                }
            }
            if z0 <= z1 {
                projector.z0 = z0 - 1e-6;
                projector.z1 = z1 + 1e-6;
            }
        }
        projector.bounds = projector.frustum(GUARD_BAND);
        projector
    }
}

fn fill_background(target: &mut Target, background: Background, s: usize) {
    let rows = target.height / s;
    for y in 0..target.height {
        let color = match background {
            Background::Transparent => [0, 0, 0, 0],
            Background::Color([r, g, b]) => [r, g, b, 255],
            Background::Theme => {
                // Per picture row, so that the samples of a pixel agree.
                let row = (y / s) as i64;
                let span = (rows as i64 - 1).max(1);
                let mix = |top: u8, bottom: u8| -> u8 {
                    let (t, b) = (i64::from(top), i64::from(bottom));
                    (t + ((b - t) * row * 2 + span).div_euclid(2 * span)) as u8
                };
                [
                    mix(THEME_TOP[0], THEME_BOTTOM[0]),
                    mix(THEME_TOP[1], THEME_BOTTOM[1]),
                    mix(THEME_TOP[2], THEME_BOTTOM[2]),
                    255,
                ]
            }
        };
        let start = y * target.width;
        target.color[start..start + target.width].fill(color);
    }
}

/// Draws a mesh's triangles; how many were not culled.
fn draw_mesh(
    target: &mut Target,
    projector: &Projector,
    mesh: &Mesh,
    blend: bool,
    clip: Option<&cut::Clip>,
) -> usize {
    shaded_triangles(projector, mesh, blend, clip, &mut |part, paint| {
        draw_triangle(target, projector, part, paint);
    })
}

/// A mesh's triangles that are not culled, shaded and cut by a section,
/// each given to `draw` with its paint; how many were not culled.
fn shaded_triangles(
    projector: &Projector,
    mesh: &Mesh,
    blend: bool,
    clip: Option<&cut::Clip>,
    draw: &mut dyn FnMut([Corner; 3], Paint),
) -> usize {
    // Each face's corners' colours, lit per vertex.
    let mut face_of = vec![0usize; mesh.triangles.len()];
    let mut t = 0usize;
    for (f, &count) in mesh.face_triangles.iter().enumerate() {
        for _ in 0..count {
            if t < face_of.len() {
                face_of[t] = f;
                t += 1;
            }
        }
    }
    let last_face = mesh.face_triangles.len().saturating_sub(1);
    for slot in face_of.iter_mut().skip(t) {
        *slot = last_face;
    }
    let camera: Vec<Vec3> = mesh.vertices.iter().map(|&v| projector.camera(v)).collect();
    let color_of = |f: usize| {
        mesh.face_colors
            .get(f)
            .or(mesh.face_colors.last())
            .copied()
            .unwrap_or(BODY_COLOR)
    };
    // A solid's faces seen from behind past a section are its cut faces.
    let cap = match clip {
        Some(_) if !blend && !mesh.double_sided => Some(cut::cap_paint(
            projector,
            mesh.cap_color
                .or(mesh.face_colors.first().copied())
                .unwrap_or(BODY_COLOR),
        )),
        _ => None,
    };
    let mut drawn = 0usize;
    for (i, triangle) in mesh.triangles.iter().enumerate() {
        if triangle
            .iter()
            .any(|&v| v as usize >= mesh.vertices.len() || v as usize >= mesh.normals.len())
        {
            continue;
        }
        let [a, b, c] = triangle.map(|v| mesh.vertices[v as usize]);
        let facet = cross(sub(b, a), sub(c, a));
        let facing = projector.faces(facet, a);
        if !facing && !mesh.double_sided && cap.is_none() {
            continue;
        }
        drawn += 1;
        let base = color_of(face_of[i]);
        let corners = triangle.map(|v| {
            let n = mesh.normals[v as usize];
            // A sheet seen from behind is lit from that side.
            let n = if facing { n } else { scale(n, -1.0) };
            Corner {
                c: camera[v as usize],
                color: projector.shade(base, n),
            }
        });
        let paint = match cap {
            Some(cap) if !facing => cap,
            _ if blend => Paint::Blend,
            _ => Paint::Opaque,
        };
        match clip {
            Some(clip) => {
                for part in cut::clip_triangle(clip, corners) {
                    draw(part, paint);
                }
            }
            None => draw(corners, paint),
        }
    }
    drawn
}

/// Clips a triangle to what is drawn and fills it.
fn draw_triangle(target: &mut Target, projector: &Projector, corners: [Corner; 3], paint: Paint) {
    within(projector, corners, |part| {
        fill(target, projector, part, paint);
    });
}

/// The part of a triangle in what is drawn (the near plane and the
/// picture's guard band, mitcad#1606), as triangles given to `draw`.
fn within<const N: usize>(
    projector: &Projector,
    corners: [Corner<N>; 3],
    mut draw: impl FnMut([Corner<N>; 3]),
) {
    let inside = |c: &Corner<N>| projector.bounds.iter().all(|b| b.value(c.c) <= 0.0);
    if corners.iter().all(inside) {
        draw(corners);
        return;
    }
    let polygon = clip_polygon(&projector.bounds, corners.to_vec());
    for k in 1..polygon.len().saturating_sub(1) {
        draw([polygon[0], polygon[k], polygon[k + 1]]);
    }
}

/// The part of a convex polygon (corners in the camera's frame, in order)
/// inside every bound, one bound after another. A side that crosses a
/// bound is cut at the point measured from its inside end, so that two
/// triangles sharing that side cut it at the same point, bit for bit.
fn clip_polygon<const N: usize>(bounds: &[Bound], mut polygon: Vec<Corner<N>>) -> Vec<Corner<N>> {
    for bound in bounds {
        let values: Vec<f64> = polygon.iter().map(|c| bound.value(c.c)).collect();
        if values.iter().all(|v| *v <= 0.0) {
            continue;
        }
        let n = polygon.len();
        let mut kept: Vec<Corner<N>> = Vec::with_capacity(n + 1);
        for k in 0..n {
            let j = (k + 1) % n;
            let (p, q) = (polygon[k], polygon[j]);
            let (vp, vq) = (values[k], values[j]);
            match (vp <= 0.0, vq <= 0.0) {
                (true, true) => kept.push(p),
                (true, false) => {
                    kept.push(p);
                    kept.push(lerp_corner(p, q, vp / (vp - vq)));
                }
                (false, true) => kept.push(lerp_corner(q, p, vq / (vq - vp))),
                (false, false) => {}
            }
        }
        if kept.len() < 3 {
            return Vec::new();
        }
        polygon = kept;
    }
    polygon
}

/// A sample a triangle covers.
struct Sample<'a, const N: usize> {
    x: usize,
    y: usize,
    /// Its place in the target's buffers.
    index: usize,
    /// Its depth key (larger: nearer).
    key: f64,
    /// The slope of the triangle's depth over two samples.
    slack: f32,
    /// The corners' shares of it, and their colours with their weights.
    shares: [f64; 3],
    weights: &'a [f64; 3],
    colors: &'a [[f64; N]; 3],
}

impl<const N: usize> Sample<'_, N> {
    /// The colour there, perspective-correct.
    fn color(&self) -> [f64; N] {
        let m = [0, 1, 2].map(|k| self.shares[k] * self.weights[k]);
        let total = m[0] + m[1] + m[2];
        let c = self.colors;
        std::array::from_fn(|i| (m[0] * c[0][i] + m[1] * c[1][i] + m[2] * c[2][i]) / total)
    }
}

/// Fills a triangle whose corners are inside the bounds (in front of the
/// eye and near the picture).
fn fill(target: &mut Target, projector: &Projector, corners: [Corner; 3], paint: Paint) {
    let (width, rows) = (target.width, 0..target.height);
    scan(width, rows, projector, corners, |sample| {
        let (index, key) = (sample.index, sample.key as f32);
        if key > target.depth[index] {
            let color = sample.color();
            let pixel = &mut target.color[index];
            match paint {
                Paint::Blend => blend(pixel, color, TRANSPARENT_OPACITY),
                Paint::Opaque => {
                    *pixel = [byte(color[0]), byte(color[1]), byte(color[2]), 255];
                    target.depth[index] = key;
                    target.slack[index] = sample.slack;
                    target.cap[index] = false;
                }
                Paint::Cap { base, line } => {
                    let [r, g, b] = if cut::hatched(sample.x, sample.y, target.samples) {
                        line
                    } else {
                        base
                    };
                    *pixel = [r, g, b, 255];
                    target.depth[index] = key;
                    target.slack[index] = sample.slack;
                    target.cap[index] = true;
                }
            }
        }
    });
}

/// Gives `draw` each sample in `rows` of a grid `width` wide that a
/// triangle covers, its corners inside the bounds.
fn scan<const N: usize>(
    width: usize,
    rows: std::ops::Range<usize>,
    projector: &Projector,
    corners: [Corner<N>; 3],
    mut draw: impl FnMut(Sample<'_, N>),
) {
    let screen = corners.map(|c| projector.screen(c.c));
    let mut fixed = screen.map(|(x, y, _)| {
        (
            (x * SUB as f64).round() as i64,
            (y * SUB as f64).round() as i64,
        )
    });
    let mut order = [0usize, 1, 2];
    let area = |f: &[(i64, i64); 3]| {
        (f[1].0 - f[0].0) * (f[2].1 - f[0].1) - (f[2].0 - f[0].0) * (f[1].1 - f[0].1)
    };
    let mut doubled = area(&fixed);
    if doubled == 0 {
        return;
    }
    if doubled < 0 {
        order = [0, 2, 1];
        fixed = [fixed[0], fixed[2], fixed[1]];
        doubled = -doubled;
    }
    let keys = order.map(|i| screen[i].2);
    // The reciprocal distance for perspective-correct colours.
    let weights = order.map(|i| {
        if projector.perspective {
            1.0 / corners[i].c[2]
        } else {
            1.0
        }
    });
    let colors = order.map(|i| corners[i].color);
    // The depth's slope over two samples (the edges' slack).
    let (x0, y0) = (screen[order[0]].0, screen[order[0]].1);
    let (x1, y1) = (screen[order[1]].0, screen[order[1]].1);
    let (x2, y2) = (screen[order[2]].0, screen[order[2]].1);
    let denominator = (x1 - x0) * (y2 - y0) - (x2 - x0) * (y1 - y0);
    let slack = if denominator.abs() > 1e-12 {
        let dkdx =
            ((keys[1] - keys[0]) * (y2 - y0) - (keys[2] - keys[0]) * (y1 - y0)) / denominator;
        let dkdy =
            ((keys[2] - keys[0]) * (x1 - x0) - (keys[1] - keys[0]) * (x2 - x0)) / denominator;
        2.0 * (dkdx.abs() + dkdy.abs())
    } else {
        0.0
    } + 1e-5 * keys.iter().fold(0.0f64, |m, k| m.max(k.abs()));
    let slack = slack as f32;
    let min_x = fixed.iter().map(|p| p.0).min().unwrap_or(0);
    let max_x = fixed.iter().map(|p| p.0).max().unwrap_or(0);
    let min_y = fixed.iter().map(|p| p.1).min().unwrap_or(0);
    let max_y = fixed.iter().map(|p| p.1).max().unwrap_or(0);
    let half = SUB / 2;
    let first_x = ((min_x - half) + SUB - 1).div_euclid(SUB).max(0);
    let last_x = (max_x - half).div_euclid(SUB).min(width as i64 - 1);
    let first_y = ((min_y - half) + SUB - 1)
        .div_euclid(SUB)
        .max(rows.start as i64);
    let last_y = (max_y - half).div_euclid(SUB).min(rows.end as i64 - 1);
    if first_x > last_x || first_y > last_y {
        return;
    }
    // Edge functions of the sides opposite each corner, with the top-left
    // rule: a sample on a side belongs to the triangle that owns the side.
    let sides = [(1usize, 2usize), (2, 0), (0, 1)];
    let mut start = [0i64; 3];
    let mut step_x = [0i64; 3];
    let mut step_y = [0i64; 3];
    let px0 = first_x * SUB + half;
    let py0 = first_y * SUB + half;
    for (k, &(a, b)) in sides.iter().enumerate() {
        let (ax, ay) = fixed[a];
        let (bx, by) = fixed[b];
        let (dx, dy) = (bx - ax, by - ay);
        let owned = dy > 0 || (dy == 0 && dx < 0);
        start[k] = dx * (py0 - ay) - dy * (px0 - ax) - i64::from(!owned);
        step_x[k] = -dy * SUB;
        step_y[k] = dx * SUB;
    }
    let area = doubled as f64;
    for py in first_y..=last_y {
        let row = py - first_y;
        let mut w = [0, 1, 2].map(|k| start[k] + step_y[k] * row);
        for px in first_x..=last_x {
            if w[0] >= 0 && w[1] >= 0 && w[2] >= 0 {
                let shares = [0, 1, 2].map(|k| w[k] as f64 / area);
                draw(Sample {
                    x: px as usize,
                    y: py as usize,
                    index: py as usize * width + px as usize,
                    key: shares[0] * keys[0] + shares[1] * keys[1] + shares[2] * keys[2],
                    slack,
                    shares,
                    weights: &weights,
                    colors: &colors,
                });
            }
            for k in 0..3 {
                w[k] += step_x[k];
            }
        }
    }
}

/// Draws a segment against the faces' depth; whether any of it is in the
/// picture.
fn draw_line(
    target: &mut Target,
    projector: &Projector,
    a: Vec3,
    b: Vec3,
    color: [u8; 3],
    s: usize,
) -> bool {
    // Clipped to the picture and its guard band (mitcad#1606), so the
    // steps, half a sample apart, are counted on the part that is drawn.
    let Some([(ax, ay, ak), (bx, by, bk)]) = projector.segment(a, b) else {
        return false;
    };
    let length = (bx - ax).abs().max((by - ay).abs());
    if !length.is_finite() {
        return false;
    }
    let steps = ((length * 2.0).ceil() as usize).max(1);
    let reach = s as f64 / 2.0;
    let rgba = [color[0], color[1], color[2], 255];
    let mut any = false;
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let x = ax + (bx - ax) * t;
        let y = ay + (by - ay) * t;
        let k = ak + (bk - ak) * t;
        let x0 = (x - reach).round() as i64;
        let y0 = (y - reach).round() as i64;
        for sy in y0..y0 + s as i64 {
            if sy < 0 || sy >= target.height as i64 {
                continue;
            }
            for sx in x0..x0 + s as i64 {
                if sx < 0 || sx >= target.width as i64 {
                    continue;
                }
                let index = sy as usize * target.width + sx as usize;
                if k >= f64::from(target.depth[index]) - f64::from(target.slack[index]) {
                    target.color[index] = rgba;
                    if let Some(cover) = target.cover.get_mut(index) {
                        *cover = cover.max(k as f32);
                    }
                    any = true;
                }
            }
        }
    }
    any
}

/// Lays a colour (sRGB, 0 to 1) over a sample, covering `cover` of it (above
/// 0, to 1). A sample's colour is not multiplied by its own cover, so what is
/// behind counts by the cover it has and the sum is divided by the new cover:
/// over an empty sample the colour stays as it is (mitcad#7210).
fn blend(pixel: &mut [u8; 4], color: [f64; 3], cover: f64) {
    let behind = f64::from(pixel[3]) / 255.0 * (1.0 - cover);
    let total = cover + behind;
    for (p, c) in pixel.iter_mut().zip(color) {
        *p = byte((c * cover + f64::from(*p) / 255.0 * behind) / total);
    }
    pixel[3] = byte(total);
}

/// The picture from the samples: each pixel the mean of its s x s samples
/// (weighted by their cover where the background is transparent).
fn downsample(target: &Target, width: usize, height: usize, s: usize, channels: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(width * height * channels);
    let count = (s * s) as u32;
    for y in 0..height {
        for x in 0..width {
            let mut sum = [0u32; 4];
            let mut weighted = [0u32; 3];
            for dy in 0..s {
                for dx in 0..s {
                    let p = target.color[(y * s + dy) * target.width + x * s + dx];
                    for i in 0..4 {
                        sum[i] += u32::from(p[i]);
                    }
                    for i in 0..3 {
                        weighted[i] += u32::from(p[i]) * u32::from(p[3]);
                    }
                }
            }
            if channels == 4 {
                for value in weighted {
                    out.push(
                        (value + sum[3] / 2)
                            .checked_div(sum[3])
                            .map_or(0, |v| v as u8),
                    );
                }
                out.push(((sum[3] + count / 2) / count) as u8);
            } else {
                for value in sum.iter().take(3) {
                    out.push(((value + count / 2) / count) as u8);
                }
            }
        }
    }
    out
}
