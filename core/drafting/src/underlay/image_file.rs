// SPDX-License-Identifier: MIT
//! An image file's size and resolution from its header (mitcad#5219): the
//! formats an attached image may have (PNG, JPEG, BMP, TIFF, GIF), read
//! without decoding the pixels, which the app does when it draws them.

/// An image file's size in pixels and its resolution, when the file
/// names one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageInfo {
    /// Its width and height in pixels.
    pub pixels: [u32; 2],
    /// Pixels per inch along x and y.
    pub dpi: Option<[f64; 2]>,
    /// The format's name in lower case (`png`, `jpeg`, `bmp`, `tiff`,
    /// `gif`).
    pub format: &'static str,
}

fn u16_be(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*b.get(at)?, *b.get(at + 1)?]))
}

fn u32_be(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes([
        *b.get(at)?,
        *b.get(at + 1)?,
        *b.get(at + 2)?,
        *b.get(at + 3)?,
    ]))
}

fn u16_le(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*b.get(at)?, *b.get(at + 1)?]))
}

fn u32_le(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes([
        *b.get(at)?,
        *b.get(at + 1)?,
        *b.get(at + 2)?,
        *b.get(at + 3)?,
    ]))
}

/// The size and resolution of an image file's bytes; refused in words for
/// a format MitCad does not attach.
pub fn image_info(bytes: &[u8]) -> Result<ImageInfo, String> {
    let found = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        png(bytes)
    } else if bytes.starts_with(&[0xff, 0xd8]) {
        jpeg(bytes)
    } else if bytes.starts_with(b"BM") {
        bmp(bytes)
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        gif(bytes)
    } else if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
        tiff(bytes)
    } else {
        return Err(
            "The file is no image MitCad attaches: it takes PNG, JPEG, BMP, TIFF and GIF images."
                .to_string(),
        );
    };
    match found {
        Some(info) if info.pixels[0] > 0 && info.pixels[1] > 0 => Ok(info),
        _ => Err("The image file is damaged: its size could not be read.".to_string()),
    }
}

/// A resolution in pixels per metre (PNG's `pHYs`, BMP's header) in
/// pixels per inch: the whole number of dots per inch the file was
/// written for when the metres are that number rounded (3937 for 100
/// dpi, 2835 for 72), else as it is.
fn per_metre_dpi(per_metre: u32) -> f64 {
    let dpi = f64::from(per_metre) * 0.0254;
    let whole = dpi.round();
    if whole > 0.0 && (whole / 0.0254).round() == f64::from(per_metre) {
        whole
    } else {
        dpi
    }
}

fn png(b: &[u8]) -> Option<ImageInfo> {
    let w = u32_be(b, 16)?;
    let h = u32_be(b, 20)?;
    let mut dpi = None;
    let mut at = 8usize;
    while at + 8 <= b.len() {
        let len = u32_be(b, at)? as usize;
        let kind = b.get(at + 4..at + 8)?;
        if kind == b"pHYs" && len >= 9 {
            let x = u32_be(b, at + 8)?;
            let y = u32_be(b, at + 12)?;
            // Unit 1: pixels per metre.
            if b.get(at + 16) == Some(&1) && x > 0 && y > 0 {
                dpi = Some([per_metre_dpi(x), per_metre_dpi(y)]);
            }
            break;
        }
        if kind == b"IDAT" || kind == b"IEND" {
            break;
        }
        at = at.checked_add(12 + len)?;
    }
    Some(ImageInfo {
        pixels: [w, h],
        dpi,
        format: "png",
    })
}

fn jpeg(b: &[u8]) -> Option<ImageInfo> {
    let mut at = 2usize;
    let mut dpi = None;
    while at + 4 <= b.len() {
        if b[at] != 0xff {
            at += 1;
            continue;
        }
        let marker = b[at + 1];
        if marker == 0xff {
            at += 1;
            continue;
        }
        if marker == 0xd8 || marker == 0x01 || (0xd0..=0xd7).contains(&marker) {
            at += 2;
            continue;
        }
        let len = usize::from(u16_be(b, at + 2)?);
        let body = at + 4;
        if marker == 0xe0 && b.get(body..body + 5) == Some(b"JFIF\0") {
            let unit = *b.get(body + 7)?;
            let x = f64::from(u16_be(b, body + 8)?);
            let y = f64::from(u16_be(b, body + 10)?);
            let per_inch = match unit {
                1 => Some(1.0),
                2 => Some(2.54),
                _ => None,
            };
            if let Some(k) = per_inch
                && x > 0.0
                && y > 0.0
            {
                dpi = Some([x * k, y * k]);
            }
        }
        let is_frame = matches!(marker, 0xc0..=0xcf) && !matches!(marker, 0xc4 | 0xc8 | 0xcc);
        if is_frame {
            let h = u16_be(b, body + 1)?;
            let w = u16_be(b, body + 3)?;
            return Some(ImageInfo {
                pixels: [u32::from(w), u32::from(h)],
                dpi,
                format: "jpeg",
            });
        }
        at = body + len.checked_sub(2)?;
    }
    None
}

fn bmp(b: &[u8]) -> Option<ImageInfo> {
    let header = u32_le(b, 14)?;
    let (w, h, dpi) = if header == 12 {
        (i64::from(u16_le(b, 18)?), i64::from(u16_le(b, 20)?), None)
    } else {
        let w = i64::from(u32_le(b, 18)? as i32);
        let h = i64::from(u32_le(b, 22)? as i32);
        let x = u32_le(b, 38).unwrap_or(0);
        let y = u32_le(b, 42).unwrap_or(0);
        let dpi = (x > 0 && y > 0).then(|| [per_metre_dpi(x), per_metre_dpi(y)]);
        (w, h, dpi)
    };
    Some(ImageInfo {
        pixels: [w.unsigned_abs() as u32, h.unsigned_abs() as u32],
        dpi,
        format: "bmp",
    })
}

fn gif(b: &[u8]) -> Option<ImageInfo> {
    Some(ImageInfo {
        pixels: [u32::from(u16_le(b, 6)?), u32::from(u16_le(b, 8)?)],
        dpi: None,
        format: "gif",
    })
}

fn tiff(b: &[u8]) -> Option<ImageInfo> {
    let little = b.starts_with(b"II");
    let r16 = |at: usize| if little { u16_le(b, at) } else { u16_be(b, at) };
    let r32 = |at: usize| if little { u32_le(b, at) } else { u32_be(b, at) };
    let ifd = r32(4)? as usize;
    let count = usize::from(r16(ifd)?);
    let (mut w, mut h) = (0u32, 0u32);
    let (mut xres, mut yres, mut unit) = (0.0f64, 0.0f64, 2u16);
    let rational = |at: usize| -> Option<f64> {
        let off = r32(at)? as usize;
        let n = r32(off)?;
        let d = r32(off + 4)?;
        (d > 0).then(|| f64::from(n) / f64::from(d))
    };
    for i in 0..count.min(512) {
        let e = ifd + 2 + i * 12;
        let tag = r16(e)?;
        let kind = r16(e + 2)?;
        let value = || -> Option<u32> {
            match kind {
                3 => r16(e + 8).map(u32::from),
                4 => r32(e + 8),
                _ => None,
            }
        };
        match tag {
            256 => w = value()?,
            257 => h = value()?,
            282 => xres = rational(e + 8).unwrap_or(0.0),
            283 => yres = rational(e + 8).unwrap_or(0.0),
            296 => unit = r16(e + 8).unwrap_or(2),
            _ => {}
        }
    }
    let per_inch = match unit {
        2 => Some(1.0),
        3 => Some(2.54),
        _ => None,
    };
    let dpi = per_inch
        .filter(|_| xres > 0.0 && yres > 0.0)
        .map(|k| [xres * k, yres * k]);
    Some(ImageInfo {
        pixels: [w, h],
        dpi,
        format: "tiff",
    })
}
