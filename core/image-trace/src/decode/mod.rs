// SPDX-License-Identifier: MIT
//! Image files decoded to brightness ([`Grey`]): PNG, BMP and
//! JPEG. Colours become their luma (Rec. 601 weights); transparent pixels
//! are laid over white paper, as the view shows an image over a light
//! background. The same files decoded to their colours ([`Rgba`],
//! mitcad#7204) are what a picture of the design draws.

mod bmp;
mod jpeg;
mod png;

use crate::grey::Grey;

/// The most pixels decoded (an image of 8192 × 8192).
pub const MAX_PIXELS: u64 = 1 << 26;

/// The file's pixels as brightness, or why they cannot be read, in words.
/// `format` is the image reference's (`png`, `jpeg`, `bmp`, `webp`,
/// `heif`).
pub fn decode(format: &str, bytes: &[u8]) -> Result<Grey, String> {
    match format {
        "png" => png::decode::<f32>(bytes).map(Grey::from),
        "jpeg" => jpeg::decode(bytes),
        "bmp" => bmp::decode::<f32>(bytes).map(Grey::from),
        "webp" => Err("a WebP image cannot be traced: insert it as a PNG or JPEG image".to_owned()),
        "heif" => Err("a HEIF image cannot be traced: insert it as a PNG or JPEG image".to_owned()),
        other => Err(format!("an image of the format {other} cannot be traced")),
    }
}

/// An image's colours, row by row from the top: red, green, blue (sRGB)
/// and alpha of each pixel, the colours not multiplied by the alpha.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rgba {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<[u8; 4]>,
}

/// The file's pixels in colour (mitcad#7204), or why they cannot be read,
/// in words; `format` as for [`decode`].
pub fn decode_rgba(format: &str, bytes: &[u8]) -> Result<Rgba, String> {
    let image = match format {
        "png" => png::decode::<[u8; 4]>(bytes)?,
        "jpeg" => jpeg::decode_colour(bytes)?,
        "bmp" => bmp::decode::<[u8; 4]>(bytes)?,
        "webp" => {
            return Err(
                "the pixels of a WebP image are not read here: insert it as a PNG or JPEG image"
                    .to_owned(),
            );
        }
        "heif" => {
            return Err(
                "the pixels of a HEIF image are not read here: insert it as a PNG or JPEG image"
                    .to_owned(),
            );
        }
        other => {
            return Err(format!(
                "the pixels of an image of the format {other} are not read here"
            ));
        }
    };
    Ok(Rgba {
        width: image.width,
        height: image.height,
        pixels: image.values,
    })
}

/// What a decoder keeps of a pixel: its brightness (`f32`) or its colour
/// (`[u8; 4]`).
pub(crate) trait Pixel: Copy {
    /// A pixel the file does not give.
    const PAPER: Self;
    /// From an 8-bit colour with its alpha (0 to 255 each).
    fn of(r: f32, g: f32, b: f32, alpha: f32) -> Self;
}

impl Pixel for f32 {
    const PAPER: Self = 1.0;
    fn of(r: f32, g: f32, b: f32, alpha: f32) -> Self {
        luma(r, g, b, alpha)
    }
}

impl Pixel for [u8; 4] {
    const PAPER: Self = [255; 4];
    fn of(r: f32, g: f32, b: f32, alpha: f32) -> Self {
        [r, g, b, alpha].map(|v| v.clamp(0.0, 255.0).round() as u8)
    }
}

/// An image as a decoder gives it, row by row from the top.
pub(crate) struct Decoded<P> {
    pub width: usize,
    pub height: usize,
    pub values: Vec<P>,
}

impl From<Decoded<f32>> for Grey {
    fn from(image: Decoded<f32>) -> Self {
        Self {
            width: image.width,
            height: image.height,
            values: image.values,
        }
    }
}

/// Why an image of `width × height` pixels is not decoded, if it is not.
pub(crate) fn check_size(width: u64, height: u64) -> Result<(), String> {
    if width == 0 || height == 0 {
        return Err("the image has no pixels".to_owned());
    }
    if width * height > MAX_PIXELS {
        return Err(format!(
            "the image has {} million pixels, more than the {} million that are read",
            width * height / 1_000_000,
            MAX_PIXELS / 1_000_000
        ));
    }
    Ok(())
}

/// The brightness of an 8-bit colour (0 to 255 each) with its alpha over
/// white.
pub(crate) fn luma(r: f32, g: f32, b: f32, alpha: f32) -> f32 {
    let y = (0.299 * r + 0.587 * g + 0.114 * b) / 255.0;
    let a = alpha / 255.0;
    y * a + (1.0 - a)
}
