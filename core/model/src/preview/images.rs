// SPDX-License-Identifier: MIT
//! The image references and decals of a preview picture (mitcad#7204):
//! each that the design shows is placed where the 3D view draws it, its
//! file's pixels decoded, and handed to the renderer with its opacity.
//!
//! - An image reference lies on its corners at the marker, by its own light
//!   bulb: `bodies`, `hidden`, `explode` and `section` are the bodies'.
//! - A decal lies on its face where the picture draws the face's body: it
//!   is left out with the body, moves with it when it is exploded and is
//!   cut with it by a section.
//! - One that cannot be drawn (a file whose pixels are not read, a plane or
//!   a face that is not there) is left out with a warning naming it.
//! - The camera does not frame them.

use std::sync::{Arc, Mutex};

use mitcad_preview::{ImageMesh, Texture};
use mitcad_vec3::{Vec3, add, sub};

use super::display_deviation;
use crate::document::{Decal, DecalSurface, Document, EmbeddedImage, InstanceView, ModelError};
use crate::kernel::Kernel;

/// The most pixels along an image's longer side that are drawn, as the 3D
/// view's textures: a larger image is drawn from a smaller copy.
const MAX_SIDE: usize = 4096;

/// How far (mm) a decal on a curved face lies off it, as the 3D view lifts
/// it, besides the picture's own mesh deviation of the body.
const CURVED_LIFT: f64 = 0.02;

/// The images decoded last, by their format and their file's SHA-256: a
/// call with several views, and the next picture of the same design, draw
/// the same ones again.
type Kept = (String, Arc<Texture>);
static KEPT: Mutex<Vec<Kept>> = Mutex::new(Vec::new());
/// The most pixels kept.
const KEPT_PIXELS: usize = MAX_SIDE * MAX_SIDE;

/// The image's pixels as they are drawn, or why they cannot be read.
fn texture(image: &EmbeddedImage) -> Result<Arc<Texture>, String> {
    let key = format!("{}/{}", image.format, image.data.sha256());
    if let Ok(kept) = KEPT.lock()
        && let Some((_, texture)) = kept.iter().find(|(known, _)| *known == key)
    {
        return Ok(Arc::clone(texture));
    }
    let bytes = crate::base64::decode(image.data.base64())
        .map_err(|e| format!("the image is no base64 data: {e}"))?;
    let decoded = mitcad_image_trace::decode_rgba(&image.format, &bytes)?;
    let texture = Texture::new(decoded.width, decoded.height, decoded.pixels)
        .ok_or_else(|| "the image has no pixels".to_owned())?;
    let texture = Arc::new(texture.at_most(MAX_SIDE));
    if let Ok(mut kept) = KEPT.lock() {
        kept.push((key, Arc::clone(&texture)));
        let pixels = |kept: &[Kept]| -> usize {
            kept.iter()
                .map(|(_, texture)| texture.size().iter().product::<usize>())
                .sum()
        };
        while pixels(&kept) > KEPT_PIXELS {
            kept.remove(0);
        }
    }
    Ok(texture)
}

impl<K: Kernel> Document<K> {
    /// The image references and decals of a picture of these placements.
    pub(super) fn preview_images(
        &self,
        instances: &[InstanceView],
        warnings: &mut Vec<String>,
    ) -> Result<Vec<ImageMesh>, ModelError> {
        let mut drawn = Vec::new();
        // The decals first: an image reference on a decal's face lies over
        // it, as one laid on the finished part.
        for decal in self.shown_decals(instances) {
            self.export_stopped()?;
            match self.decal_image(decal, instances) {
                Ok(mesh) => drawn.extend(mesh),
                Err(e) => warnings.push(format!("decal {} is not drawn: {e}", decal.name)),
            }
        }
        for image in self.image_references() {
            if !image.visible || image.opacity <= 0.0 {
                continue;
            }
            self.export_stopped()?;
            let placed = self
                .image_reference_corners(image)
                .and_then(|corners| Ok((corners, texture(&image.image)?)));
            match placed {
                Ok((corners, texture)) => drawn.push(ImageMesh {
                    vertices: corners.to_vec(),
                    normals: Vec::new(),
                    // Top left, top right, bottom right, bottom left.
                    uvs: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                    triangles: vec![[0, 3, 2], [0, 2, 1]],
                    lift: 0.0,
                    texture,
                    opacity: image.opacity,
                    through: image.through,
                }),
                Err(e) => {
                    warnings.push(format!("image reference {} is not drawn: {e}", image.name))
                }
            }
        }
        Ok(drawn)
    }

    /// The decals a picture of these placements is to show: those shown on
    /// bodies it draws, and those whose face is not there.
    fn shown_decals(&self, instances: &[InstanceView]) -> Vec<&Decal> {
        self.decals()
            .iter()
            .filter(|decal| decal.visible && decal.opacity > 0.0)
            .filter(|decal| match self.decal_place(decal) {
                Ok((body, path)) => {
                    self.body_shape(body).is_none()
                        || instances.iter().any(|i| i.body == body && i.path == path.0)
                }
                Err(_) => true,
            })
            .collect()
    }

    /// A decal on its face where its body is drawn; None when all of it
    /// lies off the face.
    fn decal_image(
        &self,
        decal: &Decal,
        instances: &[InstanceView],
    ) -> Result<Option<ImageMesh>, String> {
        let (surface, mesh) = self.decal_mesh(decal)?;
        if mesh.triangles.is_empty() {
            return Ok(None);
        }
        let (body, path) = self.decal_place(decal)?;
        let Some(instance) = instances
            .iter()
            .find(|i| i.body == body && i.path == path.0)
        else {
            return Ok(None);
        };
        // Where `explode` moves the body to.
        let placed = self.path_transform(&path.0);
        let moved = sub(instance.transform.translation, placed.translation);
        // A curved face's triangles in the picture may lie outside the
        // surface the decal's points are on.
        let lift = if surface == DecalSurface::Plane {
            0.0
        } else {
            let bounds = self
                .body_shape(body)
                .and_then(|shape| self.kernel().bounding_box(shape).ok().flatten());
            let diagonal = bounds.map_or(0.0, |b| mitcad_vec3::distance(b.min, b.max));
            CURVED_LIFT + display_deviation(diagonal)
        };
        Ok(Some(ImageMesh {
            vertices: mesh.points.iter().map(|&p| add(p, moved)).collect(),
            normals: mesh.normals,
            uvs: mesh.uvs,
            triangles: mesh
                .triangles
                .iter()
                .map(|triangle| triangle.map(|i| i as u32))
                .collect(),
            lift,
            texture: texture(&decal.image)?,
            opacity: decal.opacity,
            through: false,
        }))
    }

    /// The corners of the image references shown, for a line art's outlines.
    pub(super) fn image_outlines(&self, warnings: &mut Vec<String>) -> Vec<[Vec3; 4]> {
        let mut outlines = Vec::new();
        for image in self.image_references() {
            if !image.visible || image.opacity <= 0.0 {
                continue;
            }
            match self.image_reference_corners(image) {
                Ok(corners) => outlines.push(corners),
                Err(e) => {
                    warnings.push(format!("image reference {} is not drawn: {e}", image.name))
                }
            }
        }
        outlines
    }

    /// The warning of a picture of these placements that draws no decals,
    /// when it is to show some.
    pub(super) fn decals_not_drawn(&self, instances: &[InstanceView]) -> Option<String> {
        let names: Vec<&str> = self
            .shown_decals(instances)
            .into_iter()
            .map(|decal| decal.name.as_str())
            .collect();
        (!names.is_empty()).then(|| format!("decals are not drawn: {}", names.join(", ")))
    }

    /// The warnings of a picture of these placements that draws neither
    /// image references nor decals (the ray-traced one), naming those it is
    /// to show.
    pub fn images_not_drawn(&self, instances: &[InstanceView]) -> Vec<String> {
        let names: Vec<&str> = self
            .image_references()
            .iter()
            .filter(|image| image.visible && image.opacity > 0.0)
            .map(|image| image.name.as_str())
            .collect();
        (!names.is_empty())
            .then(|| format!("image references are not drawn: {}", names.join(", ")))
            .into_iter()
            .chain(self.decals_not_drawn(instances))
            .collect()
    }
}
