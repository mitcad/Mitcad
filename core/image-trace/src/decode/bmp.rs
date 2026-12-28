// SPDX-License-Identifier: MIT
//! BMP files: the core and the Windows headers (versions 3 to 5), 1, 4 and
//! 8 bits through a palette, 16, 24 and 32 bits (with bit fields), RLE8
//! and RLE4, rows bottom-up or top-down.

use super::{Decoded, Pixel, check_size};

fn u16_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_le_bytes(
        bytes.get(at..at + 2)?.try_into().ok()?,
    )))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

const SHORT: &str = "the BMP file is cut short";

pub(super) fn decode<P: Pixel>(bytes: &[u8]) -> Result<Decoded<P>, String> {
    if !bytes.starts_with(b"BM") {
        return Err("the image is no BMP file".to_owned());
    }
    let data_at = u32_at(bytes, 10).ok_or(SHORT)? as usize;
    let header = u32_at(bytes, 14).ok_or(SHORT)? as usize;
    let (width, height, bpp, compression, palette_at, entry, colours_used) = if header == 12 {
        let width = u16_at(bytes, 18).ok_or(SHORT)? as i64;
        let height = u16_at(bytes, 20).ok_or(SHORT)? as i64;
        let bpp = u16_at(bytes, 24).ok_or(SHORT)?;
        (width, height, bpp, 0, 14 + 12, 3, 0)
    } else if header >= 40 {
        let width = i64::from(u32_at(bytes, 18).ok_or(SHORT)? as i32);
        let height = i64::from(u32_at(bytes, 22).ok_or(SHORT)? as i32);
        let bpp = u16_at(bytes, 28).ok_or(SHORT)?;
        let compression = u32_at(bytes, 30).ok_or(SHORT)?;
        let used = u32_at(bytes, 46).ok_or(SHORT)? as usize;
        // Bit fields after a version 3 header.
        let masks = if header == 40 && matches!(compression, 3 | 6) {
            if compression == 6 { 16 } else { 12 }
        } else {
            0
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
    check_size(w as u64, h as u64)?;
    let palette: Vec<[f32; 3]> = if bpp <= 8 {
        let count = if colours_used > 0 {
            colours_used.min(256)
        } else {
            1 << bpp
        };
        (0..count)
            .map(|i| {
                let at = palette_at + i * entry;
                match bytes.get(at..at + 3) {
                    Some(c) => Ok([f32::from(c[2]), f32::from(c[1]), f32::from(c[0])]),
                    None => Err(SHORT.to_owned()),
                }
            })
            .collect::<Result<_, _>>()?
    } else {
        Vec::new()
    };
    let colour = |index: usize| -> P {
        let c = palette.get(index).copied().unwrap_or([0.0; 3]);
        P::of(c[0], c[1], c[2], 255.0)
    };
    let mut values = vec![P::PAPER; w * h];
    // The row of the image a row of the file is.
    let row_of = |r: usize| if top_down { r } else { h - 1 - r };
    match (compression, bpp) {
        (1, 8) | (2, 4) => {
            rle(bytes, data_at, w, h, bpp, &mut |x, r, index| {
                values[row_of(r) * w + x] = colour(index);
            })?;
        }
        (0 | 3 | 6, 1 | 4 | 8 | 16 | 24 | 32) => {
            let fields = if compression == 0 {
                match bpp {
                    16 => Some([0x7c00, 0x03e0, 0x001f, 0]),
                    32 => Some([0x00ff_0000, 0x0000_ff00, 0x0000_00ff, 0]),
                    _ => None,
                }
            } else {
                let at = 14 + 40;
                let alpha = if compression == 6 || header >= 56 {
                    u32_at(bytes, at + 12).unwrap_or(0)
                } else {
                    0
                };
                Some([
                    u32_at(bytes, at).ok_or(SHORT)?,
                    u32_at(bytes, at + 4).ok_or(SHORT)?,
                    u32_at(bytes, at + 8).ok_or(SHORT)?,
                    alpha,
                ])
            };
            let stride = (w * bpp as usize).div_ceil(32) * 4;
            for r in 0..h {
                let start = data_at + r * stride;
                let line = bytes.get(start..start + stride).ok_or(SHORT)?;
                let y = row_of(r);
                for x in 0..w {
                    values[y * w + x] = match bpp {
                        1 | 4 | 8 => {
                            let bit = x * bpp as usize;
                            let byte = line[bit / 8];
                            let shift = 8 - bpp as usize - bit % 8;
                            colour(usize::from((byte >> shift) & ((1u16 << bpp) - 1) as u8))
                        }
                        24 => P::of(
                            f32::from(line[x * 3 + 2]),
                            f32::from(line[x * 3 + 1]),
                            f32::from(line[x * 3]),
                            255.0,
                        ),
                        _ => {
                            let size = bpp as usize / 8;
                            let mut v = 0u32;
                            for k in 0..size {
                                v |= u32::from(line[x * size + k]) << (8 * k);
                            }
                            let [r, g, b, a] = fields.unwrap_or([0; 4]);
                            let alpha = if a == 0 { 255.0 } else { field(v, a) };
                            P::of(field(v, r), field(v, g), field(v, b), alpha)
                        }
                    };
                }
            }
        }
        _ => return Err("the BMP file's compression is not one this reads".to_owned()),
    }
    Ok(Decoded {
        width: w,
        height: h,
        values,
    })
}

/// The value of a bit field scaled to 0 to 255.
fn field(value: u32, mask: u32) -> f32 {
    if mask == 0 {
        return 0.0;
    }
    let shift = mask.trailing_zeros();
    let max = mask >> shift;
    ((value & mask) >> shift) as f32 * 255.0 / max as f32
}

/// RLE8 and RLE4 pixel data: `put(x, file row, palette index)`.
fn rle(
    bytes: &[u8],
    at: usize,
    w: usize,
    h: usize,
    bpp: u32,
    put: &mut dyn FnMut(usize, usize, usize),
) -> Result<(), String> {
    let (mut x, mut r) = (0usize, 0usize);
    let mut i = at;
    let byte = |i: usize| bytes.get(i).copied().ok_or(SHORT);
    let mut set = |x: usize, r: usize, index: usize| {
        if x < w && r < h {
            put(x, r, index);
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
                set(x, r, usize::from(index));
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
                    set(x, r, usize::from(index));
                    x += 1;
                }
                // Runs end on a 16-bit boundary.
                i += length + length % 2;
            }
        }
        if r >= h {
            return Ok(());
        }
    }
}
