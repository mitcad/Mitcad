// SPDX-License-Identifier: MIT
//! BMP, GIF and TIFF files decoded for a PDF plot (mitcad#5318): their
//! pixels as 8-bit grey or RGB samples with their transparency as alpha
//! ([`Raster`]), which [`super::pdf_image`] writes as an image object with
//! a soft mask, as it does a PNG file's.
//!
//! - BMP: the core and the Windows headers (versions 3 to 5), 1, 4 and 8
//!   bits through a palette, 16, 24 and 32 bits (with bit fields and an
//!   alpha field), RLE8 and RLE4, rows bottom-up or top-down.
//! - GIF: the first image of the file on its logical screen (the screen
//!   outside it transparent), through its local or the global colour
//!   table, its transparent colour, interlaced or not.
//! - TIFF: the first image of the file in strips or tiles, chunky or
//!   planar; grey (white or black as zero), RGB, a palette or CMYK, 1, 2,
//!   4, 8 or 16 bits a sample, with an alpha sample (associated or not);
//!   uncompressed, LZW, Deflate or PackBits, with or without the
//!   horizontal predictor. A fax-coded (CCITT) image of one strip is
//!   passed on as it is ([`Fax`]: PDF's `CCITTFaxDecode` reads it); one in
//!   several strips or in tiles is decoded ([`super::raster_fax`],
//!   mitcad#5332). A JPEG-coded image (compression 7) in strips is passed
//!   on as one JPEG stream ([`TiffJpeg`], [`super::tiff_jpeg`]: PDF's
//!   `DCTDecode` reads it); one in tiles, or in strips that cannot be
//!   joined, as a stream a tile or strip with its cell, and a CMYK one
//!   with whether its samples are inverted (mitcad#5349).

use super::pdf_image::{MAX_PIXELS, Raster};
use super::raster_fax::{self, FaxCoding};
use super::tiff_jpeg;

/// Why an image of `w × h` pixels is not decoded, if it is not.
fn check_size(kind: &str, w: usize, h: usize) -> Result<(), String> {
    if w == 0 || h == 0 || (w as u64) * (h as u64) > MAX_PIXELS {
        return Err(format!("a {kind} image of {w} x {h} pixels"));
    }
    Ok(())
}

/// The alpha of the pixels, None when every pixel is opaque.
fn alpha_kept(alpha: Vec<u8>) -> Option<Vec<u8>> {
    (!alpha.iter().all(|a| *a == 255)).then_some(alpha)
}

// --- BMP ---

const BMP_SHORT: &str = "the BMP file is cut short";

/// A BMP file's pixels.
pub(crate) fn bmp(bytes: &[u8]) -> Result<Raster, String> {
    let u16_at = |at: usize| -> Result<u32, String> {
        bytes
            .get(at..at + 2)
            .map(|b| u32::from(u16::from_le_bytes([b[0], b[1]])))
            .ok_or_else(|| BMP_SHORT.to_owned())
    };
    let u32_at = |at: usize| -> Result<u32, String> {
        bytes
            .get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .ok_or_else(|| BMP_SHORT.to_owned())
    };
    if !bytes.starts_with(b"BM") {
        return Err("no BMP file".to_owned());
    }
    let data_at = u32_at(10)? as usize;
    let header = u32_at(14)? as usize;
    let (width, height, bpp, compression, palette_at, entry, used) = if header == 12 {
        let width = i64::from(u16_at(18)?);
        let height = i64::from(u16_at(20)?);
        (width, height, u16_at(24)?, 0, 14 + 12, 3, 0)
    } else if header >= 40 {
        let width = i64::from(u32_at(18)? as i32);
        let height = i64::from(u32_at(22)? as i32);
        let bpp = u16_at(28)?;
        let compression = u32_at(30)?;
        let used = u32_at(46)? as usize;
        // The bit fields after a version 3 header.
        let masks = match (header, compression) {
            (40, 3) => 12,
            (40, 6) => 16,
            _ => 0,
        };
        (
            width,
            height,
            bpp,
            compression,
            14 + header + masks,
            4,
            used,
        )
    } else {
        return Err("the BMP file's header is not one this reads".to_owned());
    };
    let top_down = height < 0;
    let (w, h) = (
        width.unsigned_abs() as usize,
        height.unsigned_abs() as usize,
    );
    check_size("BMP", w, h)?;
    let palette: Vec<[u8; 3]> = if bpp <= 8 {
        let count = if used > 0 { used.min(256) } else { 1 << bpp };
        (0..count)
            .map(|i| {
                let at = palette_at + i * entry;
                bytes
                    .get(at..at + 3)
                    .map(|c| [c[2], c[1], c[0]])
                    .ok_or_else(|| BMP_SHORT.to_owned())
            })
            .collect::<Result<_, _>>()?
    } else {
        Vec::new()
    };
    let colour = |index: usize| palette.get(index).copied().unwrap_or([0, 0, 0]);
    let mut samples = vec![0u8; w * h * 3];
    let mut alpha = vec![255u8; w * h];
    // The row of the image a row of the file is.
    let row_of = |r: usize| if top_down { r } else { h - 1 - r };
    match (compression, bpp) {
        (1, 8) | (2, 4) => {
            // The pixels the runs skip keep the palette's first colour.
            let first = colour(0);
            for pixel in samples.as_chunks_mut::<3>().0 {
                *pixel = first;
            }
            bmp_rle(bytes, data_at, w, h, bpp, &mut |x, r, index| {
                let at = (row_of(r) * w + x) * 3;
                samples[at..at + 3].copy_from_slice(&colour(index));
            })?;
        }
        (0 | 3 | 6, 1 | 4 | 8 | 16 | 24 | 32) => {
            let fields: [u32; 4] = if compression == 0 {
                match bpp {
                    16 => [0x7c00, 0x03e0, 0x001f, 0],
                    _ => [0x00ff_0000, 0x0000_ff00, 0x0000_00ff, 0],
                }
            } else {
                let at = 14 + 40;
                let alpha = if compression == 6 || header >= 56 {
                    u32_at(at + 12).unwrap_or(0)
                } else {
                    0
                };
                [u32_at(at)?, u32_at(at + 4)?, u32_at(at + 8)?, alpha]
            };
            let bits = bpp as usize;
            let stride = (w * bits).div_ceil(32) * 4;
            for r in 0..h {
                let start = data_at + r * stride;
                let line = bytes.get(start..start + stride).ok_or(BMP_SHORT)?;
                let y = row_of(r);
                for x in 0..w {
                    let pixel = y * w + x;
                    let (rgb, a) = match bits {
                        1 | 4 | 8 => {
                            let bit = x * bits;
                            let byte = line[bit / 8];
                            let shift = 8 - bits - bit % 8;
                            let index = (byte >> shift) & (((1u16 << bits) - 1) as u8);
                            (colour(usize::from(index)), 255)
                        }
                        24 => ([line[x * 3 + 2], line[x * 3 + 1], line[x * 3]], 255),
                        _ => {
                            let size = bits / 8;
                            let mut v = 0u32;
                            for k in 0..size {
                                v |= u32::from(line[x * size + k]) << (8 * k);
                            }
                            let [mr, mg, mb, ma] = fields;
                            let a = if ma == 0 { 255 } else { field(v, ma) };
                            ([field(v, mr), field(v, mg), field(v, mb)], a)
                        }
                    };
                    samples[pixel * 3..pixel * 3 + 3].copy_from_slice(&rgb);
                    alpha[pixel] = a;
                }
            }
        }
        _ => return Err("the BMP file's compression is not one this reads".to_owned()),
    }
    // An alpha field that is zero everywhere is no transparency: such files
    // leave the byte unused.
    let alpha = if alpha.iter().all(|a| *a == 0) {
        None
    } else {
        alpha_kept(alpha)
    };
    Ok(Raster {
        width: w as u32,
        height: h as u32,
        colours: 3,
        samples,
        alpha,
    })
}

/// The value of a bit field scaled to 0 to 255.
fn field(value: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let max = u64::from(mask >> shift);
    (u64::from((value & mask) >> shift) * 255 / max) as u8
}

/// RLE8 and RLE4 pixel data: `put(x, file row, palette index)`.
fn bmp_rle(
    bytes: &[u8],
    at: usize,
    w: usize,
    h: usize,
    bpp: u32,
    put: &mut dyn FnMut(usize, usize, usize),
) -> Result<(), String> {
    let (mut x, mut r) = (0usize, 0usize);
    let mut i = at;
    let byte = |i: usize| bytes.get(i).copied().ok_or(BMP_SHORT);
    let mut set = |x: usize, r: usize, index: u8| {
        if x < w && r < h {
            put(x, r, usize::from(index));
        }
    };
    loop {
        let count = usize::from(byte(i)?);
        let value = byte(i + 1)?;
        i += 2;
        if count > 0 {
            for k in 0..count {
                let index = if bpp == 8 {
                    value
                } else if k % 2 == 0 {
                    value >> 4
                } else {
                    value & 0x0f
                };
                set(x, r, index);
                x += 1;
            }
            continue;
        }
        match value {
            0 => {
                x = 0;
                r += 1;
            }
            1 => return Ok(()),
            2 => {
                x += usize::from(byte(i)?);
                r += usize::from(byte(i + 1)?);
                i += 2;
            }
            n => {
                let n = usize::from(n);
                let length = if bpp == 8 { n } else { n.div_ceil(2) };
                for k in 0..n {
                    let index = if bpp == 8 {
                        byte(i + k)?
                    } else {
                        let b = byte(i + k / 2)?;
                        if k % 2 == 0 { b >> 4 } else { b & 0x0f }
                    };
                    set(x, r, index);
                    x += 1;
                }
                // Literal runs end on a 16-bit boundary.
                i += length + length % 2;
            }
        }
        if r >= h {
            return Ok(());
        }
    }
}

// --- LZW (GIF's and TIFF's) ---

/// An entry of an LZW string table: its string as the entry before it and
/// its last byte, its first byte and its length.
#[derive(Clone, Copy)]
struct Code {
    prefix: u16,
    last: u8,
    first: u8,
    length: u16,
}

/// The table of `roots` single bytes and the clear and end codes.
fn lzw_table(roots: usize) -> Vec<Code> {
    let mut table: Vec<Code> = (0..roots)
        .map(|i| Code {
            prefix: 0,
            last: i as u8,
            first: i as u8,
            length: 1,
        })
        .collect();
    let control = Code {
        prefix: 0,
        last: 0,
        first: 0,
        length: 0,
    };
    table.push(control);
    table.push(control);
    table
}

/// The string of `code` written at the end of `out`.
fn lzw_emit(table: &[Code], code: usize, out: &mut Vec<u8>) {
    let length = usize::from(table[code].length);
    let start = out.len();
    out.resize(start + length, 0);
    let mut c = code;
    for i in (0..length).rev() {
        out[start + i] = table[c].last;
        c = usize::from(table[c].prefix);
    }
}

/// How LZW codes are read: GIF's start with the low bits and widen when
/// the table's next code needs the wider codes; TIFF's start with the high
/// bits and widen one code earlier.
#[derive(Clone, Copy, PartialEq)]
enum LzwOrder {
    Gif,
    Tiff,
}

/// LZW data decoded, at most `limit` bytes: `roots` single-byte codes, the
/// clear code `roots` and the end code after it, codes of `width` bits at
/// first and at most 12. Data that ends without an end code gives what it
/// has.
fn lzw(
    data: &[u8],
    roots: usize,
    width: u32,
    order: LzwOrder,
    limit: usize,
) -> Result<Vec<u8>, String> {
    const BROKEN: &str = "the image's LZW data is broken";
    let (clear, end) = (roots, roots + 1);
    let first_width = width;
    let mut width = width;
    let mut table = lzw_table(roots);
    let mut previous: Option<usize> = None;
    let mut out = Vec::with_capacity(limit);
    let (mut acc, mut bits, mut at) = (0u32, 0u32, 0usize);
    'codes: while out.len() < limit {
        while bits < width {
            let Some(&b) = data.get(at) else {
                break 'codes;
            };
            at += 1;
            if order == LzwOrder::Gif {
                acc |= u32::from(b) << bits;
            } else {
                acc = (acc << 8) | u32::from(b);
            }
            bits += 8;
        }
        let mask = (1u32 << width) - 1;
        let read = if order == LzwOrder::Gif {
            let read = acc & mask;
            acc >>= width;
            read
        } else {
            let read = (acc >> (bits - width)) & mask;
            acc &= (1u32 << (bits - width)) - 1;
            read
        };
        let code = read as usize;
        bits -= width;
        if code == clear {
            table.truncate(roots + 2);
            width = first_width;
            previous = None;
            continue;
        }
        if code == end {
            break;
        }
        let Some(p) = previous else {
            if code >= roots {
                return Err(BROKEN.to_owned());
            }
            lzw_emit(&table, code, &mut out);
            previous = Some(code);
            continue;
        };
        let next = table.len();
        if code > next || (code == next && next >= 4096) {
            return Err(BROKEN.to_owned());
        }
        // The new entry: the previous string and the first byte of this
        // one (of the previous one when this code is the new entry).
        let first = if code < next {
            table[code].first
        } else {
            table[p].first
        };
        if next < 4096 {
            table.push(Code {
                prefix: p as u16,
                last: first,
                first: table[p].first,
                length: table[p].length + 1,
            });
        }
        lzw_emit(&table, code, &mut out);
        previous = Some(code);
        let wider_at = match order {
            LzwOrder::Gif => 1usize << width,
            LzwOrder::Tiff => (1usize << width) - 1,
        };
        if table.len() >= wider_at && width < 12 {
            width += 1;
        }
    }
    out.truncate(limit);
    Ok(out)
}

/// GIF's LZW image data of `min` bits a pixel, at most `limit` indices.
pub(crate) fn lzw_gif(data: &[u8], min: u8, limit: usize) -> Result<Vec<u8>, String> {
    if !(2..=8).contains(&min) {
        return Err(format!("a GIF image of LZW code size {min}"));
    }
    lzw(
        data,
        1usize << min,
        u32::from(min) + 1,
        LzwOrder::Gif,
        limit,
    )
}

/// TIFF's LZW data (the version of TIFF 6.0), at most `limit` bytes.
pub(crate) fn lzw_tiff(data: &[u8], limit: usize) -> Result<Vec<u8>, String> {
    // The older codes with their low bits first start with a zero byte
    // and an odd one.
    if data.len() >= 2 && data[0] == 0 && data[1] & 1 != 0 {
        return Err("a TIFF file of the old LZW coding".to_owned());
    }
    lzw(data, 256, 9, LzwOrder::Tiff, limit)
}

// --- GIF ---

const GIF_SHORT: &str = "the GIF file is cut short";

/// A GIF file's sub-blocks from `at` joined, and where they end (data cut
/// short gives what there is).
fn gif_sub_blocks(bytes: &[u8], mut at: usize) -> (Vec<u8>, usize) {
    let mut data = Vec::new();
    while let Some(&size) = bytes.get(at) {
        at += 1;
        if size == 0 {
            break;
        }
        let end = (at + usize::from(size)).min(bytes.len());
        data.extend_from_slice(&bytes[at..end]);
        at = end;
    }
    (data, at)
}

/// The rows of a GIF image in the order its data has them.
fn gif_rows(h: usize, interlaced: bool) -> Vec<usize> {
    if !interlaced {
        return (0..h).collect();
    }
    [(0, 8), (4, 8), (2, 4), (1, 2)]
        .into_iter()
        .flat_map(|(start, step)| (start..h).step_by(step))
        .collect()
}

/// A GIF file's first image on its logical screen.
pub(crate) fn gif(bytes: &[u8]) -> Result<Raster, String> {
    if !(bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) {
        return Err("no GIF file".to_owned());
    }
    let u16_at = |at: usize| -> Result<usize, String> {
        bytes
            .get(at..at + 2)
            .map(|b| usize::from(u16::from_le_bytes([b[0], b[1]])))
            .ok_or_else(|| GIF_SHORT.to_owned())
    };
    let byte_at = |at: usize| -> Result<u8, String> {
        bytes.get(at).copied().ok_or_else(|| GIF_SHORT.to_owned())
    };
    let (w, h) = (u16_at(6)?, u16_at(8)?);
    check_size("GIF", w, h)?;
    let flags = byte_at(10)?;
    let mut at = 13;
    let mut global: &[u8] = &[];
    if flags & 0x80 != 0 {
        let size = 3 * (2usize << (flags & 7));
        global = bytes.get(at..at + size).ok_or(GIF_SHORT)?;
        at += size;
    }
    let mut transparent: Option<u8> = None;
    loop {
        match byte_at(at)? {
            // An extension: a graphic control's transparent colour.
            0x21 => {
                let label = byte_at(at + 1)?;
                if label == 0xf9 && byte_at(at + 2)? >= 4 {
                    let packed = byte_at(at + 3)?;
                    let index = byte_at(at + 6)?;
                    transparent = (packed & 1 != 0).then_some(index);
                }
                at = gif_sub_blocks(bytes, at + 2).1;
            }
            0x2c => break,
            0x3b => return Err("the GIF file has no image".to_owned()),
            _ => return Err("the GIF file's blocks are broken".to_owned()),
        }
    }
    let (left, top) = (u16_at(at + 1)?, u16_at(at + 3)?);
    let (iw, ih) = (u16_at(at + 5)?, u16_at(at + 7)?);
    check_size("GIF", iw, ih)?;
    let packed = byte_at(at + 9)?;
    at += 10;
    let mut table = global;
    if packed & 0x80 != 0 {
        let size = 3 * (2usize << (packed & 7));
        table = bytes.get(at..at + size).ok_or(GIF_SHORT)?;
        at += size;
    }
    if table.is_empty() {
        return Err("the GIF image has no colour table".to_owned());
    }
    let min = byte_at(at)?;
    let (data, _) = gif_sub_blocks(bytes, at + 1);
    let indices = lzw_gif(&data, min, iw * ih)?;
    let mut samples = vec![0u8; w * h * 3];
    // The screen outside the image, and pixels its data leaves out,
    // transparent.
    let mut alpha = vec![0u8; w * h];
    for (k, row) in gif_rows(ih, packed & 0x40 != 0).into_iter().enumerate() {
        let y = top + row;
        if y >= h {
            continue;
        }
        for column in 0..iw {
            let x = left + column;
            let Some(&index) = indices.get(k * iw + column) else {
                break;
            };
            if x >= w {
                continue;
            }
            let pixel = y * w + x;
            let c = usize::from(index) * 3;
            let rgb = table.get(c..c + 3).unwrap_or(&[0, 0, 0]);
            samples[pixel * 3..pixel * 3 + 3].copy_from_slice(rgb);
            if Some(index) != transparent {
                alpha[pixel] = 255;
            }
        }
    }
    Ok(Raster {
        width: w as u32,
        height: h as u32,
        colours: 3,
        samples,
        alpha: alpha_kept(alpha),
    })
}

// --- TIFF ---

const TIFF_SHORT: &str = "the TIFF file is cut short";

/// PackBits data unpacked, at most `limit` bytes.
pub(crate) fn packbits(data: &[u8], limit: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(limit);
    let mut at = 0;
    while at < data.len() && out.len() < limit {
        let n = data[at] as i8;
        at += 1;
        if n >= 0 {
            let end = (at + n as usize + 1).min(data.len());
            out.extend_from_slice(&data[at..end]);
            at = end;
        } else if n != -128 {
            let count = (1 - i32::from(n)) as usize;
            if let Some(&b) = data.get(at) {
                out.resize(out.len() + count, b);
            }
            at += 1;
        }
    }
    out.truncate(limit);
    out
}

/// A fax-coded (CCITT) TIFF image as PDF's `CCITTFaxDecode` reads it.
pub(crate) struct Fax {
    pub width: u32,
    pub height: u32,
    /// PDF's `/K`: 0 one-dimensional (Modified Huffman, Group 3), above 0
    /// Group 3 with two-dimensional lines, -1 Group 4.
    pub k: i32,
    /// Each row starts on a byte (Modified Huffman's rows).
    pub byte_align: bool,
    /// The image's 1 bits are black (black is zero in the file).
    pub black_is_1: bool,
    pub data: Vec<u8>,
}

/// A JPEG-coded TIFF image (mitcad#5332) as JPEG streams, which PDF's
/// `DCTDecode` reads: one stream of the whole image, or one a tile
/// (mitcad#5349).
pub(crate) struct TiffJpeg {
    pub width: u32,
    pub height: u32,
    /// 1 (grey), 3 (colour) or 4 (CMYK, mitcad#5349).
    pub components: u8,
    /// The streams' colours are transformed when decoded (PDF's
    /// `/ColorTransform 1`): YCbCr made RGB, YCCK made CMYK; else they are
    /// RGB or CMYK as they are.
    pub transform: bool,
    /// CMYK samples stored inverted, as a stream with an Adobe marker
    /// keeps them (PDF's `/Decode [1 0 1 0 1 0 1 0]`, mitcad#5349).
    pub inverted: bool,
    /// The image's strips joined into one stream; or its tiles, or its
    /// strips that cannot be joined, each a stream of its own in its cell
    /// of the image (mitcad#5349).
    pub parts: Vec<JpegPart>,
}

/// A JPEG stream of a TIFF image and its cell: its top left pixel in the
/// image and its frame's size (a tile at the image's right or bottom edge
/// may reach past it).
pub(crate) struct JpegPart {
    pub x0: u32,
    pub y0: u32,
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// A TIFF file's first image: its pixels, or its fax-coded or JPEG-coded
/// data as it is.
pub(crate) enum Tiff {
    Pixels(Raster),
    Fax(Fax),
    Jpeg(TiffJpeg),
}

/// A TIFF file's numbers in its byte order.
struct TiffBytes<'a> {
    bytes: &'a [u8],
    little: bool,
}

impl TiffBytes<'_> {
    fn u16(&self, at: usize) -> Result<u32, String> {
        let b = self.bytes.get(at..at + 2).ok_or(TIFF_SHORT)?;
        let pair = [b[0], b[1]];
        Ok(u32::from(if self.little {
            u16::from_le_bytes(pair)
        } else {
            u16::from_be_bytes(pair)
        }))
    }

    fn u32(&self, at: usize) -> Result<u32, String> {
        let b = self.bytes.get(at..at + 4).ok_or(TIFF_SHORT)?;
        let four = [b[0], b[1], b[2], b[3]];
        Ok(if self.little {
            u32::from_le_bytes(four)
        } else {
            u32::from_be_bytes(four)
        })
    }

    /// The values of the directory entry at `entry` (bytes, shorts and
    /// longs; none of another type), in the entry or where it points.
    fn values(&self, entry: usize) -> Result<Vec<u32>, String> {
        let kind = self.u16(entry + 2)?;
        let count = self.u32(entry + 4)? as usize;
        let size = match kind {
            1 | 2 | 6 | 7 => 1,
            3 | 8 => 2,
            4 | 9 => 4,
            _ => return Ok(Vec::new()),
        };
        if count > self.bytes.len() {
            return Err(TIFF_SHORT.to_owned());
        }
        let at = if size * count <= 4 {
            entry + 8
        } else {
            self.u32(entry + 8)? as usize
        };
        (0..count)
            .map(|i| match size {
                1 => self
                    .bytes
                    .get(at + i)
                    .map(|b| u32::from(*b))
                    .ok_or_else(|| TIFF_SHORT.to_owned()),
                2 => self.u16(at + 2 * i),
                _ => self.u32(at + 4 * i),
            })
            .collect()
    }
}

/// A strip or a tile of a TIFF image: where it is in the image, its plane
/// (planar images) and its data in the file.
struct Block {
    x0: usize,
    y0: usize,
    width: usize,
    height: usize,
    plane: usize,
    offset: usize,
    length: usize,
}

/// A TIFF file's first image.
pub(crate) fn tiff(bytes: &[u8]) -> Result<Tiff, String> {
    let little = if bytes.starts_with(b"II*\0") {
        true
    } else if bytes.starts_with(b"MM\0*") {
        false
    } else {
        return Err("no TIFF file".to_owned());
    };
    let r = TiffBytes { bytes, little };
    let ifd = r.u32(4)? as usize;
    let entries = r.u16(ifd)? as usize;
    let (mut w, mut h) = (0usize, 0usize);
    let mut bits: Vec<u32> = vec![1];
    let mut compression = 1;
    let mut photometric: Option<u32> = None;
    let mut fill_order = 1;
    let mut offsets: Vec<u32> = Vec::new();
    let mut spp = 1usize;
    let mut rows_per_strip = u32::MAX as usize;
    let mut counts: Vec<u32> = Vec::new();
    let mut planar = 1;
    let mut t4_options = 0;
    let mut predictor = 1;
    let mut colour_map: Vec<u32> = Vec::new();
    let (mut tile_w, mut tile_h) = (0usize, 0usize);
    let mut extra: Vec<u32> = Vec::new();
    let mut jpeg_tables: Vec<u8> = Vec::new();
    for i in 0..entries.min(1024) {
        let e = ifd + 2 + 12 * i;
        let tag = r.u16(e)?;
        let one = || -> Result<u32, String> { Ok(r.values(e)?.first().copied().unwrap_or(0)) };
        match tag {
            256 => w = one()? as usize,
            257 => h = one()? as usize,
            258 => bits = r.values(e)?,
            259 => compression = one()?,
            262 => photometric = Some(one()?),
            266 => fill_order = one()?,
            273 | 324 => offsets = r.values(e)?,
            277 => spp = one()? as usize,
            278 => rows_per_strip = one()? as usize,
            279 | 325 => counts = r.values(e)?,
            284 => planar = one()?,
            292 => t4_options = one()?,
            317 => predictor = one()?,
            320 => colour_map = r.values(e)?,
            322 => tile_w = one()? as usize,
            323 => tile_h = one()? as usize,
            338 => extra = r.values(e)?,
            347 => jpeg_tables = r.values(e)?.into_iter().map(|b| b as u8).collect(),
            _ => {}
        }
    }
    check_size("TIFF", w, h)?;
    if spp == 0 || spp > 8 {
        return Err(format!("a TIFF image of {spp} samples a pixel"));
    }
    let bps = bits.first().copied().unwrap_or(1) as usize;
    if bits.iter().any(|b| *b as usize != bps) || !matches!(bps, 1 | 2 | 4 | 8 | 16) {
        return Err("a TIFF image of samples of other sizes than 1, 2, 4, 8 or 16 bits".to_owned());
    }
    let fax = matches!(compression, 2..=4);
    let photometric = photometric.unwrap_or(if fax { 0 } else { 1 });
    let planes = if planar == 2 { spp } else { 1 };
    // The strips or tiles of each plane.
    let mut blocks: Vec<Block> = Vec::new();
    let (across, down, block_w, block_h) = if tile_w > 0 && tile_h > 0 {
        (w.div_ceil(tile_w), h.div_ceil(tile_h), tile_w, tile_h)
    } else {
        let rows = if rows_per_strip == 0 {
            h
        } else {
            rows_per_strip.min(h)
        };
        (1, h.div_ceil(rows), w, rows)
    };
    check_size("TIFF", block_w, block_h)?;
    let per_plane = across * down;
    if offsets.len() < per_plane * planes {
        return Err("the TIFF image's strips are not all there".to_owned());
    }
    for (i, offset) in offsets.iter().take(per_plane * planes).enumerate() {
        let (plane, within) = (i / per_plane, i % per_plane);
        let (x0, y0) = ((within % across) * block_w, (within / across) * block_h);
        // A strip ends with the image; a tile is whole.
        let height = if tile_w > 0 {
            block_h
        } else {
            block_h.min(h - y0)
        };
        let samples = if planes > 1 { 1 } else { spp };
        let unpacked = (block_w * samples * bps).div_ceil(8) * height;
        let offset = *offset as usize;
        let length = counts.get(i).map_or(unpacked, |c| *c as usize);
        let length = length.min(bytes.len().saturating_sub(offset));
        blocks.push(Block {
            x0,
            y0,
            width: block_w,
            height,
            plane,
            offset,
            length,
        });
    }
    if fax {
        if bps != 1 || spp != 1 {
            return Err("a fax-coded TIFF image of more than one bit a pixel".to_owned());
        }
        if blocks.len() != 1 || tile_w > 0 {
            return fax_blocks(
                bytes,
                &blocks,
                (w, h),
                compression,
                t4_options,
                fill_order,
                photometric,
            );
        }
        let b = &blocks[0];
        let mut data = bytes
            .get(b.offset..b.offset + b.length)
            .ok_or(TIFF_SHORT)?
            .to_vec();
        if fill_order == 2 {
            for byte in &mut data {
                *byte = byte.reverse_bits();
            }
        }
        let k = match compression {
            2 => 0,
            // Group 3 with two-dimensional lines: any number of them
            // between the one-dimensional ones.
            3 if t4_options & 1 != 0 => 10_000,
            3 => 0,
            _ => -1,
        };
        return Ok(Tiff::Fax(Fax {
            width: w as u32,
            height: h as u32,
            k,
            byte_align: compression == 2,
            black_is_1: photometric == 1,
            data,
        }));
    }
    if compression == 7 {
        if planes > 1 {
            return Err("a JPEG-coded TIFF image of separate planes".to_owned());
        }
        return jpeg_blocks(
            bytes,
            &blocks,
            &jpeg_tables,
            (w, h),
            photometric,
            (bps, spp),
            tile_w > 0,
        )
        .map(Tiff::Jpeg);
    }
    match compression {
        1 | 5 | 8 | 32946 | 32773 => {}
        6 => return Err("a TIFF image of the old JPEG coding".to_owned()),
        other => return Err(format!("a TIFF image of compression {other}")),
    }
    if predictor != 1 && !(predictor == 2 && matches!(bps, 8 | 16)) {
        return Err(format!("a TIFF image of predictor {predictor}"));
    }
    let max = (1u32 << bps.min(8)) - 1;
    // Every pixel's samples, 8 bits each (a palette's indices as they are).
    let mut values = vec![0u8; w * h * spp];
    for b in &blocks {
        let samples = if planes > 1 { 1 } else { spp };
        let row_bytes = (b.width * samples * bps).div_ceil(8);
        let expected = row_bytes * b.height;
        let raw = bytes.get(b.offset..b.offset + b.length).ok_or(TIFF_SHORT)?;
        let mut data = match compression {
            1 => {
                let mut data = raw.to_vec();
                if fill_order == 2 && bps < 8 {
                    for byte in &mut data {
                        *byte = byte.reverse_bits();
                    }
                }
                data
            }
            5 => lzw_tiff(raw, expected)?,
            32773 => packbits(raw, expected),
            _ => miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(raw, expected).or_else(
                |e| {
                    if e.status == miniz_oxide::inflate::TINFLStatus::HasMoreOutput {
                        Ok(e.output)
                    } else {
                        Err("the TIFF image's Deflate data is broken".to_owned())
                    }
                },
            )?,
        };
        // A block cut short: its missing rows zero.
        data.resize(expected, 0);
        if predictor == 2 {
            for row in data.chunks_exact_mut(row_bytes) {
                if bps == 8 {
                    for i in samples..row.len() {
                        row[i] = row[i].wrapping_add(row[i - samples]);
                    }
                } else {
                    let read = |row: &[u8], i: usize| {
                        let pair = [row[2 * i], row[2 * i + 1]];
                        if little {
                            u16::from_le_bytes(pair)
                        } else {
                            u16::from_be_bytes(pair)
                        }
                    };
                    for i in samples..row.len() / 2 {
                        let v = read(row, i).wrapping_add(read(row, i - samples));
                        let pair = if little {
                            v.to_le_bytes()
                        } else {
                            v.to_be_bytes()
                        };
                        row[2 * i..2 * i + 2].copy_from_slice(&pair);
                    }
                }
            }
        }
        for row in 0..b.height {
            let y = b.y0 + row;
            if y >= h {
                break;
            }
            let line = &data[row * row_bytes..(row + 1) * row_bytes];
            for column in 0..b.width {
                let x = b.x0 + column;
                if x >= w {
                    break;
                }
                for s in 0..samples {
                    let index = column * samples + s;
                    let v = match bps {
                        16 => line[2 * index + usize::from(little)],
                        8 => line[index],
                        _ => {
                            let bit = index * bps;
                            let shift = 8 - bps - bit % 8;
                            let v = u32::from(line[bit / 8] >> shift) & max;
                            if photometric == 3 {
                                v as u8
                            } else {
                                (v * 255 / max) as u8
                            }
                        }
                    };
                    let channel = if planes > 1 { b.plane } else { s };
                    values[(y * w + x) * spp + channel] = v;
                }
            }
        }
    }
    // The colour samples, and the alpha after them.
    let base = match photometric {
        0 | 1 | 3 => 1,
        2 => 3,
        5 => 4,
        other => {
            return Err(format!(
                "a TIFF image of photometric interpretation {other}"
            ));
        }
    };
    if spp < base {
        return Err("the TIFF image has too few samples a pixel".to_owned());
    }
    let alpha_sample = match extra.first() {
        Some(kind @ (1 | 2)) if spp > base => Some((base, *kind == 1)),
        _ => None,
    };
    let palette_size = 1usize << bps.min(8);
    if photometric == 3 && (bps > 8 || colour_map.len() < 3 * palette_size) {
        return Err("the TIFF image's palette is not there".to_owned());
    }
    let colours = if base == 1 && photometric != 3 { 1 } else { 3 };
    let mut samples = vec![0u8; w * h * colours];
    let mut alpha = vec![255u8; w * h];
    for (pixel, px) in values.chunks_exact(spp).enumerate() {
        let a = alpha_sample.map_or(255, |(c, _)| px[c]);
        let mut colour = [0u8; 3];
        match photometric {
            0 => colour[0] = 255 - px[0],
            1 => colour[0] = px[0],
            2 => colour.copy_from_slice(&px[..3]),
            3 => {
                let i = usize::from(px[0]);
                for (c, out) in colour.iter_mut().enumerate() {
                    *out = (colour_map[c * palette_size + i] >> 8) as u8;
                }
            }
            _ => {
                let k = u32::from(255 - px[3]);
                for (c, out) in colour.iter_mut().enumerate() {
                    *out = (u32::from(255 - px[c]) * k / 255) as u8;
                }
            }
        }
        // Associated alpha: the colours were multiplied by it.
        if matches!(alpha_sample, Some((_, true))) && a > 0 && a < 255 {
            for c in &mut colour {
                *c = (u32::from(*c) * 255 / u32::from(a)).min(255) as u8;
            }
        }
        samples[pixel * colours..(pixel + 1) * colours].copy_from_slice(&colour[..colours]);
        alpha[pixel] = a;
    }
    Ok(Tiff::Pixels(Raster {
        width: w as u32,
        height: h as u32,
        colours,
        samples,
        alpha: alpha_kept(alpha),
    }))
}

/// A fax-coded TIFF image in several strips or in tiles (mitcad#5332):
/// each block decoded on its own and placed, its pixels grey 0 or 255.
fn fax_blocks(
    bytes: &[u8],
    blocks: &[Block],
    (w, h): (usize, usize),
    compression: u32,
    t4_options: u32,
    fill_order: u32,
    photometric: u32,
) -> Result<Tiff, String> {
    let coding = match compression {
        2 => FaxCoding::Rle,
        3 => FaxCoding::Group3 {
            two_d: t4_options & 1 != 0,
        },
        _ => FaxCoding::Group4,
    };
    // A white run's pixels are 0, which is white unless black is zero.
    let (white, black) = if photometric == 1 { (0, 255) } else { (255, 0) };
    let mut samples = vec![white; w * h];
    for b in blocks {
        let mut data = bytes
            .get(b.offset..b.offset + b.length)
            .ok_or(TIFF_SHORT)?
            .to_vec();
        if fill_order == 2 {
            for byte in &mut data {
                *byte = byte.reverse_bits();
            }
        }
        let pixels = raster_fax::decode(&data, coding, b.width, b.height)?;
        for (row, line) in pixels.chunks_exact(b.width).enumerate() {
            let y = b.y0 + row;
            if y >= h {
                break;
            }
            let columns = b.width.min(w.saturating_sub(b.x0));
            let out = &mut samples[y * w + b.x0..y * w + b.x0 + columns];
            for (pixel, value) in out.iter_mut().zip(line) {
                *pixel = if *value == 1 { black } else { white };
            }
        }
    }
    Ok(Tiff::Pixels(Raster {
        width: w as u32,
        height: h as u32,
        colours: 1,
        samples,
        alpha: None,
    }))
}

/// A JPEG-coded TIFF image (compression 7, mitcad#5332) with the file's
/// `JPEGTables`: grey (black is zero), RGB, YCbCr or CMYK (mitcad#5349), 8
/// bits a sample, no alpha. Its strips are joined into one JPEG stream;
/// its tiles (`tiled`), or strips that cannot be joined, are each made a
/// stream of its own in its cell (mitcad#5349).
fn jpeg_blocks(
    bytes: &[u8],
    blocks: &[Block],
    tables: &[u8],
    (w, h): (usize, usize),
    photometric: u32,
    (bps, spp): (usize, usize),
    tiled: bool,
) -> Result<TiffJpeg, String> {
    const OTHER_COLOURS: &str = "the TIFF image's JPEG data has other colours than the file names";
    let (components, ycbcr) = match photometric {
        1 => (1u8, false),
        2 => (3, false),
        5 => (4, false),
        6 => (3, true),
        other => {
            return Err(format!(
                "a JPEG-coded TIFF image of photometric interpretation {other}"
            ));
        }
    };
    if bps != 8 || spp != usize::from(components) {
        return Err("a JPEG-coded TIFF image of other samples than its colours' 8 bits".to_owned());
    }
    let streams: Vec<&[u8]> = blocks
        .iter()
        .map(|b| bytes.get(b.offset..b.offset + b.length).ok_or(TIFF_SHORT))
        .collect::<Result<_, _>>()?;
    // A strip's or a tile's full height (the last strip may be lower).
    let rows = blocks.first().map_or(h, |b| b.height);
    let joined = if tiled {
        None
    } else {
        tiff_jpeg::join(tables, &streams, w, h, rows).ok()
    };
    let (adobe, parts) = match joined {
        Some(joined) => {
            if joined.components != components {
                return Err(OTHER_COLOURS.to_owned());
            }
            let whole = JpegPart {
                x0: 0,
                y0: 0,
                width: w as u32,
                height: h as u32,
                data: joined.data,
            };
            (joined.adobe, vec![whole])
        }
        None => {
            let mut adobe = None;
            let mut parts = Vec::with_capacity(blocks.len());
            for (k, (b, stream)) in blocks.iter().zip(&streams).enumerate() {
                let one = tiff_jpeg::single(tables, stream)?;
                if one.components != components {
                    return Err(OTHER_COLOURS.to_owned());
                }
                // Its frame fills its cell (a strip's or a tile's width, at
                // most its height).
                if one.width != b.width || one.height > rows {
                    return Err(
                        "a JPEG-coded TIFF image whose JPEG data is of another size than its \
                         strips or tiles"
                            .to_owned(),
                    );
                }
                if k == 0 {
                    adobe = one.adobe;
                }
                parts.push(JpegPart {
                    x0: b.x0 as u32,
                    y0: b.y0 as u32,
                    width: one.width as u32,
                    height: one.height as u32,
                    data: one.data,
                });
            }
            (adobe, parts)
        }
    };
    // An Adobe marker's CMYK is inverted, its transform 2 YCCK; a CMYK
    // stream without the marker keeps the file's samples (zero no ink).
    let cmyk = components == 4;
    Ok(TiffJpeg {
        width: w as u32,
        height: h as u32,
        components,
        transform: if cmyk { adobe == Some(2) } else { ycbcr },
        inverted: cmyk && adobe.is_some(),
        parts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gif_lzw_reads_a_code_that_is_the_next_entry() {
        // Six zeros at code size 2: clear, 0, 6 ("00"), 7 ("000") and the
        // end code, the last one 4 bits wide.
        assert_eq!(lzw_gif(&[0x84, 0x5f], 2, 6).unwrap(), vec![0; 6]);
        // The end code stops it; the limit cuts it.
        assert_eq!(lzw_gif(&[0x84, 0x5f], 2, 4).unwrap(), vec![0; 4]);
        assert!(lzw_gif(&[0x84], 1, 6).is_err());
    }

    #[test]
    fn tiff_lzw_reads_its_codes_high_bits_first() {
        // Six 7s: clear, 7, 258 ("7 7"), 259 ("7 7 7"), end, 9 bits each.
        let data = [0x80, 0x01, 0xe0, 0x50, 0x38, 0x08];
        assert_eq!(lzw_tiff(&data, 6).unwrap(), vec![7; 6]);
    }

    #[test]
    fn packbits_unpacks_the_tiff_specification_s_example() {
        let packed = [
            0xfe, 0xaa, 0x02, 0x80, 0x00, 0x2a, 0xfd, 0xaa, 0x03, 0x80, 0x00, 0x2a, 0x22, 0xf7,
            0xaa,
        ];
        let mut expected = vec![0xaa, 0xaa, 0xaa, 0x80, 0x00, 0x2a];
        expected.extend([0xaa; 4]);
        expected.extend([0x80, 0x00, 0x2a, 0x22]);
        expected.extend([0xaa; 10]);
        assert_eq!(packbits(&packed, 100), expected);
        assert_eq!(packbits(&packed, 4), expected[..4]);
    }

    #[test]
    fn a_one_pixel_transparent_gif_is_read() {
        // The well-known smallest transparent GIF: one pixel of colour 0,
        // which its graphic control makes transparent.
        let gif_file = [
            b'G', b'I', b'F', b'8', b'9', b'a', 1, 0, 1, 0, 0x80, 0, 0, 0, 0, 0, 0xff, 0xff, 0xff,
            0x21, 0xf9, 4, 1, 0, 0, 0, 0, 0x2c, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, 0x44, 1, 0, 0x3b,
        ];
        let raster = gif(&gif_file).unwrap();
        assert_eq!((raster.width, raster.height, raster.colours), (1, 1, 3));
        assert_eq!(raster.alpha, Some(vec![0]));
    }

    #[test]
    fn a_fax_coded_tiff_is_passed_on_with_its_coding() {
        // A Group 4 image of 8 by 2 pixels in one strip, black as one.
        let mut f = b"II*\0".to_vec();
        f.extend(8u32.to_le_bytes());
        let entries: [(u16, u16, u32); 7] = [
            (256, 3, 8),
            (257, 3, 2),
            (258, 3, 1),
            (259, 3, 4),
            (262, 3, 1),
            (273, 4, 98),
            (279, 4, 3),
        ];
        f.extend((entries.len() as u16).to_le_bytes());
        for (tag, kind, value) in entries {
            f.extend(tag.to_le_bytes());
            f.extend(kind.to_le_bytes());
            f.extend(1u32.to_le_bytes());
            if kind == 3 {
                f.extend((value as u16).to_le_bytes());
                f.extend([0, 0]);
            } else {
                f.extend(value.to_le_bytes());
            }
        }
        f.extend(0u32.to_le_bytes());
        assert_eq!(f.len(), 98);
        f.extend([0x12, 0x34, 0x56]);
        let Tiff::Fax(fax) = tiff(&f).unwrap() else {
            panic!("not passed on");
        };
        assert_eq!((fax.width, fax.height, fax.k), (8, 2, -1));
        assert!(fax.black_is_1 && !fax.byte_align);
        assert_eq!(fax.data, [0x12, 0x34, 0x56]);
    }
}
