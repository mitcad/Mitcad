// SPDX-License-Identifier: MIT
//! PNG files: chunks read, the image data inflated and unfiltered (Adam7's
//! seven passes when interlaced), every colour type and bit depth, with
//! the transparency of an alpha channel, a palette's `tRNS` or a colour
//! key laid over white.

use super::{check_size, luma};
use crate::grey::Grey;

pub(super) fn decode(bytes: &[u8]) -> Result<Grey, String> {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    if !bytes.starts_with(SIGNATURE) {
        return Err("the image is no PNG file".to_owned());
    }
    let mut at = SIGNATURE.len();
    let mut header: Option<[u32; 2]> = None;
    let (mut depth, mut colour, mut interlace) = (0u8, 0u8, 0u8);
    let mut palette: Vec<u8> = Vec::new();
    let mut transparency: Vec<u8> = Vec::new();
    let mut data: Vec<u8> = Vec::new();
    while at + 8 <= bytes.len() {
        let length =
            u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]) as usize;
        let kind = &bytes[at + 4..at + 8];
        let body = bytes
            .get(at + 8..(at + 8).saturating_add(length))
            .ok_or("the PNG file is cut short")?;
        match kind {
            b"IHDR" if body.len() >= 13 => {
                let width = u32::from_be_bytes([body[0], body[1], body[2], body[3]]);
                let height = u32::from_be_bytes([body[4], body[5], body[6], body[7]]);
                header = Some([width, height]);
                depth = body[8];
                colour = body[9];
                interlace = body[12];
            }
            b"PLTE" => palette = body.to_vec(),
            b"tRNS" => transparency = body.to_vec(),
            b"IDAT" => data.extend_from_slice(body),
            b"IEND" => break,
            _ => {}
        }
        at += 12 + length;
    }
    let [width, height] = header.ok_or("the PNG file has no header")?;
    check_size(u64::from(width), u64::from(height))?;
    let channels: usize = match colour {
        0 | 3 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        _ => return Err("the PNG file's colour type is not one of the standard's".to_owned()),
    };
    let valid = match colour {
        0 => matches!(depth, 1 | 2 | 4 | 8 | 16),
        3 => matches!(depth, 1 | 2 | 4 | 8),
        _ => matches!(depth, 8 | 16),
    };
    if !valid || interlace > 1 {
        return Err("the PNG file's header is not one of the standard's".to_owned());
    }
    if colour == 3 && palette.is_empty() {
        return Err("the PNG file has no palette".to_owned());
    }
    let bits = channels * usize::from(depth);
    let step = bits.div_ceil(8);
    let (w, h) = (width as usize, height as usize);
    let expected: usize = passes(w, h, interlace == 1)
        .iter()
        .map(|p| p.rows * (1 + (p.columns * bits).div_ceil(8)))
        .sum();
    let raw = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&data, expected)
        .map_err(|_| "the PNG file's image data is broken".to_owned())?;
    if raw.len() < expected {
        return Err("the PNG file's image data is cut short".to_owned());
    }
    let key: Option<Vec<u16>> = match colour {
        0 if transparency.len() >= 2 => {
            Some(vec![u16::from_be_bytes([transparency[0], transparency[1]])])
        }
        2 if transparency.len() >= 6 => Some(
            transparency[..6]
                .chunks(2)
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .collect(),
        ),
        _ => None,
    };
    let max = (1u32 << depth) - 1;
    let mut values = vec![1.0f32; w * h];
    let mut offset = 0;
    for pass in passes(w, h, interlace == 1) {
        let row_bytes = (pass.columns * bits).div_ceil(8);
        let mut previous = vec![0u8; row_bytes];
        for row in 0..pass.rows {
            let filter = raw[offset];
            let mut line = raw[offset + 1..offset + 1 + row_bytes].to_vec();
            offset += 1 + row_bytes;
            unfilter(filter, &mut line, &previous, step)?;
            for column in 0..pass.columns {
                let x = pass.x0 + column * pass.dx;
                let y = pass.y0 + row * pass.dy;
                let mut samples = [0u16; 4];
                for (c, sample) in samples.iter_mut().enumerate().take(channels) {
                    *sample = match depth {
                        16 => {
                            let i = (column * channels + c) * 2;
                            u16::from_be_bytes([line[i], line[i + 1]])
                        }
                        8 => u16::from(line[column * channels + c]),
                        _ => {
                            let bit = (column * channels + c) * usize::from(depth);
                            let byte = line[bit / 8];
                            let shift = 8 - usize::from(depth) - bit % 8;
                            u16::from((byte >> shift) & max as u8)
                        }
                    };
                }
                // A sample on 0 to 255.
                let eight = |v: u16| -> f32 {
                    match depth {
                        16 => f32::from(v) / 257.0,
                        8 => f32::from(v),
                        _ => f32::from(v) * 255.0 / max as f32,
                    }
                };
                values[y * w + x] = match colour {
                    3 => {
                        let index = usize::from(samples[0]);
                        let rgb = palette.get(index * 3..index * 3 + 3).unwrap_or(&[0, 0, 0]);
                        let alpha = transparency.get(index).copied().unwrap_or(255);
                        luma(
                            f32::from(rgb[0]),
                            f32::from(rgb[1]),
                            f32::from(rgb[2]),
                            f32::from(alpha),
                        )
                    }
                    0 | 4 => {
                        let v = eight(samples[0]);
                        let alpha = if colour == 4 {
                            eight(samples[1])
                        } else if key.as_deref() == Some(&samples[..1]) {
                            0.0
                        } else {
                            255.0
                        };
                        luma(v, v, v, alpha)
                    }
                    _ => {
                        let alpha = if colour == 6 {
                            eight(samples[3])
                        } else if key.as_deref() == Some(&samples[..3]) {
                            0.0
                        } else {
                            255.0
                        };
                        luma(
                            eight(samples[0]),
                            eight(samples[1]),
                            eight(samples[2]),
                            alpha,
                        )
                    }
                };
            }
            previous = line;
        }
    }
    Ok(Grey {
        width: w,
        height: h,
        values,
    })
}

/// One pass of a PNG image: where its pixels lie, its columns and rows.
struct Pass {
    x0: usize,
    y0: usize,
    dx: usize,
    dy: usize,
    columns: usize,
    rows: usize,
}

/// The whole image, or Adam7's seven passes (the empty ones left out).
fn passes(w: usize, h: usize, interlaced: bool) -> Vec<Pass> {
    if !interlaced {
        return vec![Pass {
            x0: 0,
            y0: 0,
            dx: 1,
            dy: 1,
            columns: w,
            rows: h,
        }];
    }
    const ADAM7: [(usize, usize, usize, usize); 7] = [
        (0, 0, 8, 8),
        (4, 0, 8, 8),
        (0, 4, 4, 8),
        (2, 0, 4, 4),
        (0, 2, 2, 4),
        (1, 0, 2, 2),
        (0, 1, 1, 2),
    ];
    ADAM7
        .iter()
        .map(|&(x0, y0, dx, dy)| Pass {
            x0,
            y0,
            dx,
            dy,
            columns: if w > x0 { (w - x0).div_ceil(dx) } else { 0 },
            rows: if h > y0 { (h - y0).div_ceil(dy) } else { 0 },
        })
        .filter(|p| p.columns > 0 && p.rows > 0)
        .collect()
}

/// A row unfiltered in place (filters 0 to 4) against the row above.
fn unfilter(filter: u8, line: &mut [u8], previous: &[u8], step: usize) -> Result<(), String> {
    match filter {
        0 => {}
        1 => {
            for i in step..line.len() {
                line[i] = line[i].wrapping_add(line[i - step]);
            }
        }
        2 => {
            for (byte, up) in line.iter_mut().zip(previous) {
                *byte = byte.wrapping_add(*up);
            }
        }
        3 => {
            for i in 0..line.len() {
                let left = if i >= step {
                    u16::from(line[i - step])
                } else {
                    0
                };
                let average = ((left + u16::from(previous[i])) / 2) as u8;
                line[i] = line[i].wrapping_add(average);
            }
        }
        4 => {
            for i in 0..line.len() {
                let a = if i >= step {
                    i16::from(line[i - step])
                } else {
                    0
                };
                let b = i16::from(previous[i]);
                let c = if i >= step {
                    i16::from(previous[i - step])
                } else {
                    0
                };
                let p = a + b - c;
                let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
                let predictor = if pa <= pb && pa <= pc {
                    a
                } else if pb <= pc {
                    b
                } else {
                    c
                };
                line[i] = line[i].wrapping_add(predictor as u8);
            }
        }
        _ => return Err("the PNG file's image data is broken".to_owned()),
    }
    Ok(())
}
