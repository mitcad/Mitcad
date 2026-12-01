// SPDX-License-Identifier: MIT
//! Image files decoded to brightness ([`Grey`]): PNG, BMP and baseline
//! JPEG. Colours become their luma (Rec. 601 weights); transparent pixels
//! are laid over white paper, as the view shows an image over a light
//! background.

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
        "png" => png::decode(bytes),
        "jpeg" => jpeg::decode(bytes),
        "bmp" => bmp::decode(bytes),
        "webp" => Err("a WebP image cannot be traced: insert it as a PNG or JPEG image".to_owned()),
        "heif" => Err("a HEIF image cannot be traced: insert it as a PNG or JPEG image".to_owned()),
        other => Err(format!("an image of the format {other} cannot be traced")),
    }
}

/// Why an image of `width × height` pixels is not decoded, if it is not.
pub(crate) fn check_size(width: u64, height: u64) -> Result<(), String> {
    if width == 0 || height == 0 {
        return Err("the image has no pixels".to_owned());
    }
    if width * height > MAX_PIXELS {
        return Err(format!(
            "the image has {} million pixels, more than the {} million that are traced",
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
