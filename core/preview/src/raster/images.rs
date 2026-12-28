// SPDX-License-Identifier: MIT
//! Images drawn in a preview picture (mitcad#7204): image references on
//! their planes and decals on their faces, as the 3D view draws them.
//!
//! - An image reference is seen from both sides and unlit; a decal (a mesh
//!   with normals) is lit as the face it lies on and cut by a section with
//!   it. Their pixels are blended by the image's alpha times the opacity.
//! - They are drawn when the bodies and their edges are, so a picture
//!   without an image is drawn as if this file were not there. An image is
//!   hidden behind the opaque bodies by depth, in front of a face it lies
//!   on by one sample of its slope; an edge or an overlay in front of it or
//!   on its plane stays over it (`Target::cover`), and one behind it is
//!   seen through it. One drawn `through` the bodies lies over them all.
//! - Every image's samples at a place are kept from the farthest to the
//!   nearest, those on one plane in their order in the scene, so images that
//!   cross are drawn right. A transparent body in front of an image tints
//!   it: blending the image with that body over it onto the finished picture
//!   gives what drawing the image first and the body over it would.
//! - An image drawn smaller than its pixels is averaged by a whole power of
//!   two first, chosen by the picture's share of it, then sampled between
//!   its four nearest pixels; so the thin lines of a scanned drawing stay.
//!
//! The picture is worked through in bands of rows, which bounds the memory
//! of the samples kept.

use std::ops::Range;
use std::sync::Arc;

use mitcad_vec3::{Vec3, add, cross, scale, sub};

use super::{
    Corner, Projector, Scene, TRANSPARENT_OPACITY, Target, byte, cut, lit, scan, shaded_triangles,
    within,
};

/// The samples of a band of rows.
const BAND_SAMPLES: usize = 1 << 20;
/// No layer: the end of a place's list.
const NONE: u32 = u32::MAX;

/// An image's pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct Texture {
    width: usize,
    height: usize,
    /// The image's width and height in these pixels: less than `width` and
    /// `height` where the last column and row are of a part of a pixel.
    pub(super) span: [f64; 2],
    /// Red, green, blue (sRGB) and alpha, rows from the top, the colours
    /// not multiplied by the alpha.
    pub(super) pixels: Vec<[u8; 4]>,
}

impl Texture {
    /// An image of `width` x `height` pixels; None when it has none or
    /// their number is another.
    pub fn new(width: usize, height: usize, pixels: Vec<[u8; 4]>) -> Option<Self> {
        let count = width.checked_mul(height)?;
        (count > 0 && pixels.len() == count).then_some(Self {
            width,
            height,
            span: [width as f64, height as f64],
            pixels,
        })
    }

    /// The image with at most `side` pixels on its longer side, made smaller
    /// by a whole factor where it has more.
    pub fn at_most(self, side: usize) -> Self {
        let factor = self.width.max(self.height).div_ceil(side.max(1));
        if factor <= 1 {
            self
        } else {
            self.shrunk(factor)
        }
    }

    /// Its width and height in pixels.
    pub fn size(&self) -> [usize; 2] {
        [self.width, self.height]
    }

    /// The image smaller by a whole `factor`: each pixel the mean of the
    /// `factor` x `factor` it covers, the colours weighted by the alpha.
    pub(super) fn shrunk(&self, factor: usize) -> Self {
        let width = self.width.div_ceil(factor);
        let height = self.height.div_ceil(factor);
        let mut pixels = Vec::with_capacity(width * height);
        for y in 0..height {
            let rows = y * factor..((y + 1) * factor).min(self.height);
            for x in 0..width {
                let columns = x * factor..((x + 1) * factor).min(self.width);
                let count = (rows.len() * columns.len()) as u64;
                let (mut color, mut alpha) = ([0u64; 3], 0u64);
                for row in rows.clone() {
                    let start = row * self.width;
                    for p in &self.pixels[start + columns.start..start + columns.end] {
                        let a = u64::from(p[3]);
                        for (sum, c) in color.iter_mut().zip(p) {
                            *sum += u64::from(*c) * a;
                        }
                        alpha += a;
                    }
                }
                let [r, g, b] = color.map(|sum| {
                    (sum + alpha / 2)
                        .checked_div(alpha)
                        .map_or(0, |mean| mean as u8)
                });
                pixels.push([r, g, b, ((alpha + count / 2) / count) as u8]);
            }
        }
        Self {
            width,
            height,
            span: self.span.map(|s| s / factor as f64),
            pixels,
        }
    }

    /// The colour and the alpha (0 to 1) at the image's coordinates (0 to
    /// 1, `v` down), between the four nearest pixels, the image's border
    /// going on past it.
    fn sample(&self, u: f64, v: f64) -> ([f64; 3], f64) {
        // The first of the two pixels along a side, the second, its share.
        let between = |at: f64, span: f64, count: usize| {
            let last = (count - 1) as f64;
            let at = (at * span - 0.5).clamp(0.0, last);
            let first = at.floor();
            let second = (first + 1.0).min(last);
            (first as usize, second as usize, at - first)
        };
        let (x0, x1, s) = between(u, self.span[0], self.width);
        let (y0, y1, t) = between(v, self.span[1], self.height);
        // Multiplied by the alpha, so that a transparent pixel gives no colour.
        let pixel = |x: usize, y: usize| {
            let [r, g, b, a] = self.pixels[y * self.width + x].map(|c| f64::from(c) / 255.0);
            [r * a, g * a, b * a, a]
        };
        // (Equal pixels stay what they are, to the last bit.)
        let mix = |p: [f64; 4], q: [f64; 4], share: f64| -> [f64; 4] {
            std::array::from_fn(|i| p[i] + (q[i] - p[i]) * share)
        };
        let upper = mix(pixel(x0, y0), pixel(x1, y0), s);
        let lower = mix(pixel(x0, y1), pixel(x1, y1), s);
        let [r, g, b, alpha] = mix(upper, lower, t);
        if alpha <= 0.0 {
            return ([0.0; 3], 0.0);
        }
        ([r, g, b].map(|c| c / alpha), alpha)
    }
}

/// An image where it lies in the design.
#[derive(Debug, Clone)]
pub struct ImageMesh {
    pub vertices: Vec<Vec3>,
    /// A unit normal per vertex out of the body the image lies on: the image
    /// is then lit as the body's face is and cut by a section with it.
    /// Empty for an image of its own: unlit, whole.
    pub normals: Vec<Vec3>,
    /// The image's coordinates at each vertex, 0 to 1, `v` down from its
    /// top edge.
    pub uvs: Vec<[f64; 2]>,
    /// Counter-clockwise seen from outside the body.
    pub triangles: Vec<[u32; 3]>,
    /// How far an image with normals is lifted off its body toward the
    /// eye's side, mm.
    pub lift: f64,
    pub texture: Arc<Texture>,
    /// 0 (not seen) to 1; the image's own alpha is multiplied by it.
    pub opacity: f64,
    /// Drawn over the bodies instead of hidden behind them.
    pub through: bool,
}

/// An image's triangles in the picture, their corners' values the image's
/// coordinates and the light there, and the image as large as it is drawn.
struct Shown {
    parts: Vec<[Corner<4>; 3]>,
    texture: Arc<Texture>,
    opacity: f64,
    lit: bool,
}

/// An image's or a transparent body's sample.
#[derive(Clone, Copy)]
struct Layer {
    key: f32,
    /// sRGB and, of an image, its alpha.
    color: [u8; 4],
    image: bool,
    /// The next nearer one at the place.
    next: u32,
}

/// The layers of a band of rows, each place's from the farthest.
struct Layers {
    first: Vec<u32>,
    all: Vec<Layer>,
}

impl Layers {
    /// Puts an image's sample over those that lie farther or, within
    /// `same`, as far.
    fn add_image(&mut self, place: usize, key: f32, same: f32, color: [u8; 4]) {
        let mut before = NONE;
        let mut at = self.first[place];
        while at != NONE && self.all[at as usize].key <= key + same {
            before = at;
            at = self.all[at as usize].next;
        }
        self.insert(place, before, at, key, color, true);
    }

    /// Puts a transparent body's sample over those in front of which it
    /// lies by more than `same`; one behind every image is not kept.
    fn add_body(&mut self, place: usize, key: f32, same: f32, color: [u8; 4]) {
        let mut before = NONE;
        let mut at = self.first[place];
        while at != NONE && self.all[at as usize].key + same < key {
            before = at;
            at = self.all[at as usize].next;
        }
        if before != NONE {
            self.insert(place, before, at, key, color, false);
        }
    }

    fn insert(
        &mut self,
        place: usize,
        before: u32,
        next: u32,
        key: f32,
        color: [u8; 4],
        image: bool,
    ) {
        let new = self.all.len() as u32;
        self.all.push(Layer {
            key,
            color,
            image,
            next,
        });
        if before == NONE {
            self.first[place] = new;
        } else {
            self.all[before as usize].next = new;
        }
    }

    /// Blends a place's images onto its sample, the farthest first, each
    /// with the transparent bodies in front of it over it.
    fn blend(&self, place: usize, pixel: &mut [u8; 4]) {
        let mut at = self.first[place];
        while at != NONE {
            let layer = self.all[at as usize];
            at = layer.next;
            if !layer.image {
                continue;
            }
            let mut color = [0, 1, 2].map(|i| f64::from(layer.color[i]) / 255.0);
            let mut front = layer.next;
            while front != NONE {
                let body = self.all[front as usize];
                front = body.next;
                if !body.image {
                    let o = TRANSPARENT_OPACITY;
                    for (c, over) in color.iter_mut().zip(body.color) {
                        *c = f64::from(over) / 255.0 * o + *c * (1.0 - o);
                    }
                }
            }
            let alpha = f64::from(layer.color[3]) / 255.0;
            // What is behind has its own cover on a transparent background.
            let behind = f64::from(pixel[3]) / 255.0 * (1.0 - alpha);
            let cover = alpha + behind;
            if cover <= 0.0 {
                continue;
            }
            for (p, c) in pixel.iter_mut().zip(color) {
                *p = byte((c * alpha + f64::from(*p) / 255.0 * behind) / cover);
            }
            pixel[3] = byte(cover);
        }
    }
}

/// Draws the scene's images that are drawn `through` the bodies, or those
/// that are not, onto the finished bodies and edges.
pub(super) fn draw(
    target: &mut Target,
    projector: &Projector,
    scene: &Scene,
    clip: Option<&cut::Clip>,
    through: bool,
) {
    let images: Vec<Shown> = scene
        .images
        .iter()
        .filter(|image| image.through == through)
        .filter_map(|image| shown(projector, image, clip))
        .collect();
    if images.is_empty() || target.width == 0 {
        return;
    }
    let rows = (BAND_SAMPLES / target.width).max(1);
    let mut start = 0;
    while start < target.height {
        let end = (start + rows).min(target.height);
        draw_band(target, projector, scene, clip, through, &images, start..end);
        start = end;
    }
}

/// An image's part in the picture; None when nothing of it is seen.
fn shown(projector: &Projector, image: &ImageMesh, clip: Option<&cut::Clip>) -> Option<Shown> {
    if image.opacity.is_nan() || image.opacity <= 0.0 {
        return None;
    }
    let lit = !image.normals.is_empty();
    let mut parts: Vec<[Corner<4>; 3]> = Vec::new();
    for triangle in &image.triangles {
        let known = |i: usize| {
            i < image.vertices.len() && i < image.uvs.len() && (!lit || i < image.normals.len())
        };
        let triangle = triangle.map(|i| i as usize);
        if !triangle.into_iter().all(known) {
            continue;
        }
        let [a, b, c] = triangle.map(|i| image.vertices[i]);
        let side = if projector.faces(cross(sub(b, a), sub(c, a)), a) {
            1.0
        } else {
            -1.0
        };
        let corners = triangle.map(|i| {
            let [u, v] = image.uvs[i];
            let (at, (light, shine)) = if lit {
                // Seen from behind (a sheet's back), lit and lifted there.
                let normal = scale(image.normals[i], side);
                (
                    add(image.vertices[i], scale(normal, image.lift)),
                    projector.lighting(normal),
                )
            } else {
                (image.vertices[i], (1.0, 0.0))
            };
            Corner {
                c: projector.camera(at),
                color: [u, v, light, shine],
            }
        });
        let mut keep = |part: [Corner<4>; 3]| {
            within(projector, part, |part| parts.push(part));
        };
        match clip {
            Some(clip) if lit => {
                for part in cut::clip_triangle(clip, corners) {
                    keep(part);
                }
            }
            _ => keep(corners),
        }
    }
    // The image's pixels to a sample of the picture, over all that is seen.
    let twice = |[a, b, c]: [[f64; 2]; 3]| {
        ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs()
    };
    let (mut pixels, mut samples) = (0.0, 0.0);
    for part in &parts {
        pixels += twice(part.map(|corner| [corner.color[0], corner.color[1]]));
        samples += twice(part.map(|corner| {
            let (x, y, _) = projector.screen(corner.c);
            [x, y]
        }));
    }
    if samples <= 0.0 {
        return None;
    }
    let [width, height] = image.texture.size();
    let mut each = pixels * (width * height) as f64 / samples;
    let mut factor = 1usize;
    while each >= 2.0 && factor < width.max(height) {
        each /= 4.0;
        factor *= 2;
    }
    Some(Shown {
        parts,
        texture: if factor == 1 {
            Arc::clone(&image.texture)
        } else {
            Arc::new(image.texture.shrunk(factor))
        },
        opacity: image.opacity.min(1.0),
        lit,
    })
}

/// Draws the images in a band of rows.
fn draw_band(
    target: &mut Target,
    projector: &Projector,
    scene: &Scene,
    clip: Option<&cut::Clip>,
    through: bool,
    images: &[Shown],
    rows: Range<usize>,
) {
    let width = target.width;
    let start = rows.start * width;
    let mut layers = Layers {
        first: vec![NONE; rows.len() * width],
        all: Vec::new(),
    };
    for image in images {
        for part in &image.parts {
            scan(width, rows.clone(), projector, *part, |sample| {
                let (index, key) = (sample.index, sample.key as f32);
                let same = sample.slack * 0.5;
                if !through
                    && (key + same <= target.depth[index]
                        || key <= target.cover[index] + sample.slack)
                {
                    return;
                }
                let [u, v, light, shine] = sample.color();
                let (color, alpha) = image.texture.sample(u, v);
                let alpha = byte(alpha * image.opacity);
                if alpha == 0 {
                    return;
                }
                let color = if image.lit {
                    lit(color, (light, shine))
                } else {
                    color
                };
                let [r, g, b] = color.map(byte);
                layers.add_image(index - start, key, same, [r, g, b, alpha]);
            });
        }
    }
    if layers.all.is_empty() {
        return;
    }
    // The transparent bodies in front of them.
    if !through {
        for mesh in scene.meshes.iter().filter(|mesh| mesh.transparent) {
            shaded_triangles(projector, mesh, true, clip, &mut |part, _| {
                within(projector, part, |part| {
                    scan(width, rows.clone(), projector, part, |sample| {
                        let (index, key) = (sample.index, sample.key as f32);
                        let place = index - start;
                        if layers.first[place] != NONE && key > target.depth[index] {
                            let [r, g, b] = sample.color().map(byte);
                            layers.add_body(place, key, sample.slack * 0.5, [r, g, b, 255]);
                        }
                    });
                });
            });
        }
    }
    let colors = &mut target.color[start..rows.end * width];
    for (place, pixel) in colors.iter_mut().enumerate() {
        layers.blend(place, pixel);
    }
}
