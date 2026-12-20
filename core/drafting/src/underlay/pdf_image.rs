// SPDX-License-Identifier: MIT
//! A PDF page's images (mitcad#5319): an image XObject's or an inline
//! image's samples decoded once, when the page is read, into a PNG file's
//! bytes (red, green and blue, with alpha when the image has a soft mask,
//! a mask or a color key, or is a stencil mask painted in the fill color),
//! or a JPEG image's bytes kept as they are; their depths (1, 2, 4, 8 and
//! 16 bits), decode ranges and color spaces as the format's specification
//! defines them. The page keeps the bytes; the views and the plots draw
//! the image from a file of them in MitCad's folder of the user's cache
//! ([`image_file`]), as an attached image's, at the view's resolution.

use std::collections::HashMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use super::pdf_color::ColorSpace;
use super::pdf_file::{Dict, Obj, PdfFile};
use super::pdf_function::Bits;

/// The most pixels an image of a page keeps; a larger one is not drawn.
pub const MAX_PIXELS: u64 = 40_000_000;

/// An image decoded: its size in pixels, its file's bytes, whether they
/// are a JPEG file's (else a PNG file's) and whether it has transparent
/// pixels.
pub(crate) struct Decoded {
    pub width: u32,
    pub height: u32,
    pub bytes: Vec<u8>,
    pub jpeg: bool,
    pub alpha: bool,
}

/// An inline image's dictionary with its abbreviated keys and names
/// written out.
pub(crate) fn expand_inline(dict: &Dict) -> Dict {
    let mut out = Dict::new();
    for (k, v) in dict {
        let key = match k.as_str() {
            "BPC" => "BitsPerComponent",
            "CS" => "ColorSpace",
            "D" => "Decode",
            "DP" => "DecodeParms",
            "F" => "Filter",
            "H" => "Height",
            "IM" => "ImageMask",
            "I" => "Interpolate",
            "W" => "Width",
            "L" => "Length",
            other => other,
        };
        let value = match v {
            Obj::Name(n) if key == "Filter" => Obj::Name(filter_name(n).to_string()),
            Obj::Array(items) if key == "Filter" => Obj::Array(
                items
                    .iter()
                    .map(|i| match i {
                        Obj::Name(n) => Obj::Name(filter_name(n).to_string()),
                        other => other.clone(),
                    })
                    .collect(),
            ),
            other => other.clone(),
        };
        out.insert(key.to_string(), value);
    }
    out
}

fn filter_name(n: &str) -> &str {
    match n {
        "AHx" => "ASCIIHexDecode",
        "A85" => "ASCII85Decode",
        "LZW" => "LZWDecode",
        "Fl" => "FlateDecode",
        "RL" => "RunLengthDecode",
        "CCF" => "CCITTFaxDecode",
        "DCT" => "DCTDecode",
        other => other,
    }
}

fn numbers(file: &PdfFile, o: Option<&Obj>) -> Vec<f64> {
    match o.map(|o| file.resolve(o)) {
        Some(Obj::Array(items)) => items.iter().filter_map(|i| file.resolve(i).num()).collect(),
        _ => Vec::new(),
    }
}

fn flag(file: &PdfFile, d: &Dict, key: &str) -> bool {
    matches!(file.entry(d, key), Obj::Bool(true))
}

/// An image's samples, as read: `n` per pixel, each up to 16 bits.
struct Samples<'a> {
    data: &'a [u8],
    width: usize,
    n: usize,
    bits: u32,
    row: usize,
}

impl<'a> Samples<'a> {
    fn new(data: &'a [u8], width: usize, n: usize, bits: u32) -> Self {
        let row = (width * n * bits as usize).div_ceil(8);
        Samples {
            data,
            width,
            n,
            bits,
            row,
        }
    }

    /// The samples of row `y`, `n` per pixel.
    fn row(&self, y: usize) -> Vec<u32> {
        let start = (y * self.row).min(self.data.len());
        let end = (start + self.row).min(self.data.len());
        let bytes = &self.data[start..end];
        let count = self.width * self.n;
        if self.bits == 8 {
            let mut v: Vec<u32> = bytes.iter().map(|b| u32::from(*b)).collect();
            v.resize(count, 0);
            return v;
        }
        let mut reader = Bits::new(bytes);
        (0..count)
            .map(|_| reader.read(self.bits).unwrap_or(0))
            .collect()
    }
}

/// Decodes an image: `fill` the color a stencil mask paints in.
pub(crate) fn decode(
    file: &PdfFile,
    dict: &Dict,
    raw: &[u8],
    resources: &Dict,
    fill: [u8; 3],
) -> Result<Decoded, String> {
    let width = file.entry(dict, "Width").num().unwrap_or(0.0);
    let height = file.entry(dict, "Height").num().unwrap_or(0.0);
    if width.is_nan() || height.is_nan() || width < 1.0 || height < 1.0 {
        return Err("an image has no size".to_string());
    }
    let (w, h) = (width as usize, height as usize);
    if (w as u64) * (h as u64) > MAX_PIXELS {
        return Err("an image has more pixels than an underlay keeps".to_string());
    }
    let (data, coding) = file.decode_image(dict, raw)?;
    let stencil = flag(file, dict, "ImageMask");
    let decode_given = numbers(file, dict.get("Decode"));
    if let Some((name, _)) = &coding {
        return match name.as_str() {
            "DCTDecode" | "DCT" => {
                let space = dict
                    .get("ColorSpace")
                    .and_then(|c| ColorSpace::parse(file, c, resources));
                let plain_space = matches!(
                    space,
                    Some(ColorSpace::Gray | ColorSpace::Rgb | ColorSpace::Cmyk)
                );
                let default_decode = space.as_ref().is_some_and(|s| {
                    decode_given.is_empty() || decode_given == s.default_decode(8)
                });
                let masked = dict.contains_key("SMask") || dict.contains_key("Mask");
                if stencil || !plain_space || !default_decode || masked {
                    return Err("a JPEG image with a mask or a color space of its own".to_string());
                }
                if !data.starts_with(&[0xff, 0xd8]) {
                    return Err("a JPEG image is damaged".to_string());
                }
                Ok(Decoded {
                    width: w as u32,
                    height: h as u32,
                    bytes: data,
                    jpeg: true,
                    alpha: false,
                })
            }
            "JPXDecode" => Err("a JPEG 2000 image".to_string()),
            "JBIG2Decode" => Err("a JBIG2 image".to_string()),
            _ => Err("a fax-coded image".to_string()),
        };
    }
    let mut rgba = vec![0u8; w * h * 4];
    let mut alpha = false;
    if stencil {
        // A stencil: the fill color where a sample is 0 (decoded).
        let inverted = decode_given.first().is_some_and(|d| *d == 1.0);
        let samples = Samples::new(&data, w, 1, 1);
        for y in 0..h {
            let row = samples.row(y);
            for x in 0..w {
                let paint = (row[x] == 0) != inverted;
                let p = &mut rgba[(y * w + x) * 4..(y * w + x) * 4 + 4];
                p.copy_from_slice(&[fill[0], fill[1], fill[2], if paint { 255 } else { 0 }]);
            }
        }
        return Ok(Decoded {
            width: w as u32,
            height: h as u32,
            bytes: png(w as u32, h as u32, &rgba, true),
            jpeg: false,
            alpha: true,
        });
    }
    let space = dict
        .get("ColorSpace")
        .and_then(|c| ColorSpace::parse(file, c, resources))
        .ok_or_else(|| "an image's color space is not one MitCad reads".to_string())?;
    let bits = file.entry(dict, "BitsPerComponent").num().unwrap_or(8.0) as u32;
    if !matches!(bits, 1 | 2 | 4 | 8 | 16) {
        return Err("an image's sample depth is not one MitCad reads".to_string());
    }
    let n = space.components().max(1);
    let decode = if decode_given.len() == 2 * n {
        decode_given
    } else {
        space.default_decode(bits)
    };
    let top = ((1u64 << bits) - 1) as f64;
    let plain = bits == 8
        && decode == space.default_decode(8)
        && matches!(space, ColorSpace::Gray | ColorSpace::Rgb | ColorSpace::Cmyk);
    let samples = Samples::new(&data, w, n, bits);
    let mut cache: HashMap<u64, [u8; 3]> = HashMap::new();
    let key_fits = n * (bits as usize) <= 64;
    // A color key: the raw samples within its ranges are not painted.
    let key_mask: Vec<f64> = match dict.get("Mask").map(|m| file.resolve(m)) {
        Some(Obj::Array(items)) => items.iter().filter_map(|i| file.resolve(i).num()).collect(),
        _ => Vec::new(),
    };
    for y in 0..h {
        let row = samples.row(y);
        for x in 0..w {
            let s = &row[x * n..x * n + n];
            let rgb = if plain {
                let c: Vec<f64> = s.iter().map(|v| f64::from(*v) / 255.0).collect();
                space.rgb(&c).unwrap_or([255, 255, 255])
            } else {
                let key = key_fits.then(|| s.iter().fold(0u64, |k, v| (k << bits) | u64::from(*v)));
                match key.and_then(|k| cache.get(&k).copied()) {
                    Some(c) => c,
                    None => {
                        let c: Vec<f64> = s
                            .iter()
                            .enumerate()
                            .map(|(i, v)| {
                                let (d0, d1) = (decode[2 * i], decode[2 * i + 1]);
                                d0 + f64::from(*v) * (d1 - d0) / top
                            })
                            .collect();
                        let rgb = space.rgb(&c).unwrap_or([255, 255, 255]);
                        if let Some(k) = key
                            && cache.len() < 1 << 16
                        {
                            cache.insert(k, rgb);
                        }
                        rgb
                    }
                }
            };
            let masked = key_mask.len() == 2 * n
                && s.iter().enumerate().all(|(i, v)| {
                    let v = f64::from(*v);
                    v >= key_mask[2 * i] && v <= key_mask[2 * i + 1]
                });
            let i = (y * w + x) * 4;
            rgba[i..i + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], if masked { 0 } else { 255 }]);
            alpha |= masked;
        }
    }
    // A soft mask (gray, its own size) or a stencil mask: the alpha.
    let soft = dict.get("SMask").map(|m| file.resolve(m));
    let hard = match dict.get("Mask").map(|m| file.resolve(m)) {
        Some(s @ Obj::Stream(..)) => Some(s),
        _ => None,
    };
    if let Some(Obj::Stream(md, mraw)) = soft.clone().or(hard.clone()) {
        let is_soft = soft.is_some();
        let mw = file.entry(&md, "Width").num().unwrap_or(0.0).max(0.0) as usize;
        let mh = file.entry(&md, "Height").num().unwrap_or(0.0).max(0.0) as usize;
        if mw > 0 && mh > 0 && (mw as u64) * (mh as u64) <= MAX_PIXELS {
            let (mdata, mcoding) = file.decode_image(&md, &mraw)?;
            if mcoding.is_some() {
                return Err("an image's mask is coded as an image of its own".to_string());
            }
            let mbits = if is_soft {
                file.entry(&md, "BitsPerComponent").num().unwrap_or(8.0) as u32
            } else {
                1
            };
            if !matches!(mbits, 1 | 2 | 4 | 8 | 16) {
                return Err("an image's mask depth is not one MitCad reads".to_string());
            }
            let mtop = ((1u64 << mbits) - 1) as f64;
            let md_decode = numbers(file, md.get("Decode"));
            let inverted = md_decode.first().is_some_and(|d| *d == 1.0);
            let ms = Samples::new(&mdata, mw, 1, mbits);
            let mut rows: Vec<Option<Vec<u32>>> = vec![None; mh];
            for y in 0..h {
                let my = (y * mh / h).min(mh - 1);
                if rows[my].is_none() {
                    rows[my] = Some(ms.row(my));
                }
                let mrow = rows[my].as_deref().unwrap_or(&[]);
                for x in 0..w {
                    let mx = (x * mw / w).min(mw - 1);
                    let v = f64::from(mrow.get(mx).copied().unwrap_or(0)) / mtop;
                    let v = if inverted { 1.0 - v } else { v };
                    // A soft mask's gray is the opacity; a stencil's 1 is
                    // not painted.
                    let a = if is_soft { v } else { 1.0 - v };
                    let i = (y * w + x) * 4 + 3;
                    let old = f64::from(rgba[i]) / 255.0;
                    rgba[i] = (old * a * 255.0).round().clamp(0.0, 255.0) as u8;
                }
            }
            alpha = true;
        }
    }
    Ok(Decoded {
        width: w as u32,
        height: h as u32,
        bytes: png(w as u32, h as u32, &rgba, alpha),
        jpeg: false,
        alpha,
    })
}

// --- PNG and base-64 ----------------------------------------------------------------

/// The CRC-32 of PNG's chunks.
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for b in bytes {
        crc ^= u32::from(*b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend(kind);
    out.extend(data);
    let crc = crc32(&out[start..]);
    out.extend(crc.to_be_bytes());
}

/// A PNG file of RGBA pixels (rows from the top): RGB when `alpha` is
/// false (the alpha left out).
pub(crate) fn png(width: u32, height: u32, rgba: &[u8], alpha: bool) -> Vec<u8> {
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend(width.to_be_bytes());
    ihdr.extend(height.to_be_bytes());
    ihdr.extend([8, if alpha { 6 } else { 2 }, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    let channels = if alpha { 4 } else { 3 };
    let mut raw = Vec::with_capacity((width as usize * channels + 1) * height as usize);
    for row in rgba.chunks(width as usize * 4) {
        raw.push(0);
        for p in row.chunks(4) {
            raw.extend_from_slice(&p[..channels]);
        }
    }
    let packed = miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6);
    chunk(&mut out, b"IDAT", &packed);
    chunk(&mut out, b"IEND", &[]);
    out
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Bytes in base 64 (with padding).
pub(crate) fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let v = (u32::from(c[0]) << 16)
            | (u32::from(c.get(1).copied().unwrap_or(0)) << 8)
            | u32::from(c.get(2).copied().unwrap_or(0));
        for k in 0..4 {
            if k <= c.len() {
                out.push(char::from(BASE64[((v >> (18 - 6 * k)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The bytes of base 64; what is not of its alphabet is passed over.
pub(crate) fn unbase64(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut acc, mut have) = (0u32, 0u32);
    for c in text.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        acc = (acc << 6) | u32::from(v);
        have += 6;
        if have >= 8 {
            have -= 8;
            out.push((acc >> have) as u8);
            acc &= (1 << have) - 1;
        }
    }
    out
}

/// A SHA-256 in hexadecimal, an image's name in the cache.
pub(crate) fn id_of(bytes: &[u8]) -> String {
    mitcad_model_base::Sha256::of(bytes)
        .0
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

// --- The images' files ------------------------------------------------------------

static DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

static WRITTEN: LazyLock<Mutex<HashMap<String, PathBuf>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Sets the folder the files of PDF pages' images are written to (the
/// tests'); None: [`image_dir`]'s default.
pub fn set_image_dir(dir: Option<PathBuf>) {
    *DIR.lock().unwrap_or_else(|e| e.into_inner()) = dir;
    WRITTEN.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// The folder of PDF pages' images: the one set ([`set_image_dir`]),
/// else `MITCAD_PDF_IMAGE_DIR`, else `pdf-images` in MitCad's folder of the
/// user's cache.
pub fn image_dir() -> PathBuf {
    if let Some(dir) = DIR.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        return dir;
    }
    if let Some(dir) = std::env::var_os("MITCAD_PDF_IMAGE_DIR").filter(|d| !d.is_empty()) {
        return PathBuf::from(dir);
    }
    cache_root().join("pdf-images")
}

/// MitCad's folder of the user's cache.
fn cache_root() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .map(|d| d.join("MitCad").join("Cache"))
    } else if cfg!(target_os = "macos") {
        home.map(|h| h.join("Library").join("Caches").join("MitCad"))
    } else {
        std::env::var_os("XDG_CACHE_HOME")
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .or_else(|| home.map(|h| h.join(".cache")))
            .map(|d| d.join("mitcad"))
    };
    base.unwrap_or_else(|| std::env::temp_dir().join("mitcad"))
}

/// The file of a page's image (its id, its bytes in base 64, a JPEG's or
/// a PNG's), written into [`image_dir`] when it is not there yet; None
/// when it cannot be written.
pub fn image_file(id: &str, data: &str, jpeg: bool) -> Option<PathBuf> {
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    if let Some(path) = WRITTEN.lock().unwrap_or_else(|e| e.into_inner()).get(id) {
        return Some(path.clone());
    }
    let dir = image_dir();
    let path = dir.join(format!("{id}.{}", if jpeg { "jpg" } else { "png" }));
    if !path.is_file() {
        let bytes = unbase64(data);
        if bytes.is_empty() {
            return None;
        }
        write_whole(&dir, &path, &bytes).ok()?;
    }
    WRITTEN
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(id.to_string(), path.clone());
    Some(path)
}

/// Writes a file whole: into a file of its own beside it, then renamed.
fn write_whole(dir: &Path, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    static COUNT: Mutex<u64> = Mutex::new(0);
    std::fs::create_dir_all(dir)?;
    let n = {
        let mut c = COUNT.lock().unwrap_or_else(|e| e.into_inner());
        *c += 1;
        *c
    };
    let part = path.with_extension(format!("{}-{n}.part", std::process::id()));
    {
        let mut f = std::fs::File::create(&part)?;
        f.write_all(bytes)?;
        f.flush()?;
    }
    let renamed = std::fs::rename(&part, path);
    if renamed.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    match renamed {
        Ok(()) => Ok(()),
        // Another writer was first: the same bytes are there.
        Err(_) if path.is_file() => Ok(()),
        Err(e) => Err(e),
    }
}
