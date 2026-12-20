// SPDX-License-Identifier: MIT
//! A 2D drafting image plotted (mitcad#5219), for the PDF and SVG writers:
//! its file read where MitCad last found it (or its stored path when that
//! is absolute), its kind by its first bytes, its place on the sheet as a
//! matrix of its unit square, and its brightness and contrast as a linear
//! map of each tone (PDF's `/Decode`, SVG's `feComponentTransfer`). The
//! PDF holds every kind the drawing attaches as image objects (PNG and
//! JPEG; BMP, GIF and TIFF decoded, mitcad#5318); SVG holds every kind as
//! it is.

use mitcad_model::drafting::render::ImagePaint;

use super::plot::PlotLayer;

/// An image file's bytes and their media type.
pub struct ImageFile {
    pub bytes: Vec<u8>,
    /// `image/png`, `image/jpeg`, `image/bmp`, `image/gif` or
    /// `image/tiff`.
    pub mime: &'static str,
}

/// The media type of an image file's bytes; None for another kind.
pub fn mime_of(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xff, 0xd8]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"BM") {
        Some("image/bmp")
    } else if bytes.starts_with(b"GIF8") {
        Some("image/gif")
    } else if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
        Some("image/tiff")
    } else {
        None
    }
}

/// The file of a plotted image: where MitCad last found it, else its
/// stored path when absolute; None when neither reads as an image.
pub fn read(paint: &ImagePaint) -> Option<ImageFile> {
    let candidates = [paint.found.as_str(), paint.file.as_str()];
    for path in candidates.into_iter().filter(|p| !p.is_empty()) {
        let path = std::path::Path::new(path);
        if !path.is_absolute() {
            continue;
        }
        if let Ok(bytes) = std::fs::read(path)
            && let Some(mime) = mime_of(&bytes)
        {
            return Some(ImageFile { bytes, mime });
        }
    }
    None
}

/// The tone map of an image's brightness and contrast (50 and 50 keep
/// it): a tone `t` (0 to 1) shown as `t * slope + intercept`; None when it
/// is kept.
pub fn tone_map(brightness: u8, contrast: u8) -> Option<(f64, f64)> {
    if brightness == 50 && contrast == 50 {
        return None;
    }
    let slope = f64::from(contrast.min(100)) / 50.0;
    let shift = (f64::from(brightness.min(100)) - 50.0) / 50.0;
    Some((slope, 0.5 - 0.5 * slope + shift))
}

/// The image's corners on the sheet: its lower left, its lower right, its
/// upper left (millimetres, y up).
pub fn corners(layer: &PlotLayer, paint: &ImagePaint) -> [[f64; 2]; 3] {
    let at = layer.place(paint.at[0], paint.at[1]);
    let s = layer.scale;
    [
        at,
        [at[0] + paint.u[0] * s, at[1] + paint.u[1] * s],
        [at[0] + paint.v[0] * s, at[1] + paint.v[1] * s],
    ]
}

/// The image's whole parallelogram in its space, closed, as flat points
/// (for an inverted clip's outer ring and the white under it).
pub fn outline(paint: &ImagePaint) -> Vec<f64> {
    let [x, y] = paint.at;
    let [ux, uy] = paint.u;
    let [vx, vy] = paint.v;
    vec![
        x,
        y,
        x + ux,
        y + uy,
        x + ux + vx,
        y + uy + vy,
        x + vx,
        y + vy,
        x,
        y,
    ]
}
