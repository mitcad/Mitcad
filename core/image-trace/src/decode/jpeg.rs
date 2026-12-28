// SPDX-License-Identifier: MIT
//! Baseline and progressive JPEG files (ITU T.81, Huffman coding, 8-bit
//! samples). For the brightness only the first component (the luma, or the
//! grey of a grey image) is transformed back to pixels, the others read
//! past; for the colours (mitcad#7204) all three are.
//! Restart markers are followed. A progressive file's scans (mitcad#6169)
//! are gathered into the components' coefficients, transformed at the
//! end. Lossless, arithmetic-coded, 12-bit and four-component (CMYK) files
//! are refused in words.

use super::{Decoded, Pixel, check_size};
use crate::grey::Grey;

/// The natural place of each coefficient in the zig-zag order.
const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

const SHORT: &str = "the JPEG file is cut short";
const BROKEN: &str = "the JPEG file's image data is broken";

/// The most scans of a progressive file read (encoders write about ten).
const MOST_SCANS: usize = 200;

#[derive(Debug, Clone, Default)]
struct Component {
    id: u8,
    h: usize,
    v: usize,
    quant: usize,
}

/// A component's samples, block by block, `width` a row.
struct Plane {
    samples: Vec<f32>,
    width: usize,
}

/// A progressive file's coefficients of a component, 64 a block (natural
/// order, not yet multiplied by the quantizers), `across` blocks a row.
struct Coefficients {
    values: Vec<i16>,
    across: usize,
}

/// A file's decoded components: the first, or all three of a colour image.
struct Frame {
    width: usize,
    height: usize,
    components: Vec<Component>,
    planes: Vec<Plane>,
    /// The three components are red, green and blue, not luma and chroma.
    rgb: bool,
}

impl Frame {
    /// Component `k`'s sample (0 to 255) at the image's pixel `(x, y)`.
    fn sample(&self, k: usize, x: usize, y: usize, most: (usize, usize)) -> f32 {
        let (c, plane) = (&self.components[k], &self.planes[k]);
        let (px, py) = (x * c.h / most.0, y * c.v / most.1);
        plane.samples[py * plane.width + px]
    }

    /// The components' largest sampling factors, across and down.
    fn most(&self) -> (usize, usize) {
        let h = self.components.iter().map(|c| c.h).max().unwrap_or(1);
        let v = self.components.iter().map(|c| c.v).max().unwrap_or(1);
        (h, v)
    }
}

/// A Huffman table by the code lengths' first and last codes (T.81 F.2.2.3).
#[derive(Debug, Clone)]
struct Huffman {
    max_code: [i32; 18],
    val_ptr: [i32; 17],
    min_code: [i32; 17],
    values: Vec<u8>,
}

impl Huffman {
    fn new(counts: &[u8; 16], values: Vec<u8>) -> Self {
        let mut max_code = [-1i32; 18];
        let mut val_ptr = [0i32; 17];
        let mut min_code = [0i32; 17];
        let mut code = 0i32;
        let mut k = 0i32;
        for l in 1..=16 {
            let n = i32::from(counts[l - 1]);
            if n > 0 {
                val_ptr[l] = k;
                min_code[l] = code;
                code += n;
                k += n;
                max_code[l] = code - 1;
            }
            code <<= 1;
        }
        max_code[17] = i32::MAX;
        Self {
            max_code,
            val_ptr,
            min_code,
            values,
        }
    }

    fn decode(&self, bits: &mut Bits<'_>) -> Result<u8, String> {
        let mut code = bits.bit() as i32;
        for l in 1..=16 {
            if code <= self.max_code[l] {
                let at = self.val_ptr[l] + code - self.min_code[l];
                return self
                    .values
                    .get(at as usize)
                    .copied()
                    .ok_or_else(|| BROKEN.to_owned());
            }
            code = (code << 1) | bits.bit() as i32;
        }
        Err(BROKEN.to_owned())
    }
}

/// The entropy-coded bits, 0xFF 0x00 read as 0xFF; a marker ends them
/// (zeros after it).
struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    acc: u32,
    count: u32,
}

impl<'a> Bits<'a> {
    fn new(data: &'a [u8], at: usize) -> Self {
        Self {
            data,
            at,
            acc: 0,
            count: 0,
        }
    }

    fn fill(&mut self) {
        while self.count <= 24 {
            let mut byte = 0u32;
            if let Some(&b) = self.data.get(self.at) {
                if b == 0xff {
                    // A stuffed 0xFF; a marker is not read.
                    if self.data.get(self.at + 1) == Some(&0) {
                        byte = 0xff;
                        self.at += 2;
                    }
                } else {
                    byte = u32::from(b);
                    self.at += 1;
                }
            }
            self.acc |= byte << (24 - self.count);
            self.count += 8;
        }
    }

    fn bit(&mut self) -> u32 {
        self.bits(1)
    }

    fn bits(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        if self.count < n {
            self.fill();
        }
        let v = self.acc >> (32 - n);
        self.acc <<= n;
        self.count -= n;
        v
    }

    /// `s` bits as a signed value (T.81 F.2.2.1, EXTEND).
    fn receive_extend(&mut self, s: u8) -> i32 {
        if s == 0 {
            return 0;
        }
        let s = u32::from(s.min(16));
        let v = self.bits(s) as i32;
        if v < (1 << (s - 1)) {
            v - (1 << s) + 1
        } else {
            v
        }
    }

    /// After a restart marker: the bits left of the byte dropped, the
    /// marker read.
    fn restart(&mut self) {
        self.acc = 0;
        self.count = 0;
        while self.at + 1 < self.data.len() {
            if self.data[self.at] == 0xff && (0xd0..=0xd7).contains(&self.data[self.at + 1]) {
                self.at += 2;
                return;
            }
            if self.data[self.at] == 0xff && self.data[self.at + 1] != 0 {
                // Another marker: no restart there.
                return;
            }
            self.at += 1;
        }
    }
}

/// The place after the entropy-coded data starting at `at`: the next
/// marker that is neither a stuffed 0xFF nor a restart.
fn next_marker(data: &[u8], mut at: usize) -> usize {
    while at + 1 < data.len() {
        if data[at] == 0xff {
            let next = data[at + 1];
            if next != 0 && !(0xd0..=0xd7).contains(&next) && next != 0xff {
                return at;
            }
        }
        at += 1;
    }
    data.len()
}

fn u16_at(data: &[u8], at: usize) -> Result<usize, String> {
    data.get(at..at + 2)
        .map(|b| usize::from(u16::from_be_bytes([b[0], b[1]])))
        .ok_or_else(|| SHORT.to_owned())
}

/// The inverse DCT's weights: `C(u) cos((2x + 1) u π / 16) / 2`.
fn idct_table() -> [[f32; 8]; 8] {
    let mut t = [[0.0f32; 8]; 8];
    for (x, row) in t.iter_mut().enumerate() {
        for (u, w) in row.iter_mut().enumerate() {
            let c = if u == 0 {
                std::f32::consts::FRAC_1_SQRT_2
            } else {
                1.0
            };
            *w = c * ((2 * x + 1) as f32 * u as f32 * std::f32::consts::PI / 16.0).cos() / 2.0;
        }
    }
    t
}

/// A block of coefficients (natural order) back to its 8 × 8 samples.
fn idct(coef: &[f32; 64], table: &[[f32; 8]; 8], out: &mut [f32; 64]) {
    let mut rows = [0.0f32; 64];
    // Along each row: v fixed, x from u.
    for v in 0..8 {
        for x in 0..8 {
            let mut s = 0.0;
            for u in 0..8 {
                s += table[x][u] * coef[v * 8 + u];
            }
            rows[v * 8 + x] = s;
        }
    }
    for x in 0..8 {
        for y in 0..8 {
            let mut s = 0.0;
            for v in 0..8 {
                s += table[y][v] * rows[v * 8 + x];
            }
            out[y * 8 + x] = (s + 128.0).clamp(0.0, 255.0);
        }
    }
}

/// The image's brightness: its first component.
pub(super) fn decode(data: &[u8]) -> Result<Grey, String> {
    let frame = read(data, false)?;
    let most = frame.most();
    let mut values = Vec::with_capacity(frame.width * frame.height);
    for y in 0..frame.height {
        for x in 0..frame.width {
            values.push(frame.sample(0, x, y, most) / 255.0);
        }
    }
    Ok(Grey {
        width: frame.width,
        height: frame.height,
        values,
    })
}

/// The image's colours (mitcad#7204): luma and chroma after JFIF (BT.601,
/// the chroma's samples repeated where there are fewer), or red, green and
/// blue as they are; grey for an image of one component.
pub(super) fn decode_colour(data: &[u8]) -> Result<Decoded<[u8; 4]>, String> {
    let frame = read(data, true)?;
    let most = frame.most();
    let mut values = Vec::with_capacity(frame.width * frame.height);
    for y in 0..frame.height {
        for x in 0..frame.width {
            let first = frame.sample(0, x, y, most);
            let [r, g, b] = if frame.planes.len() < 3 {
                [first; 3]
            } else {
                let second = frame.sample(1, x, y, most);
                let third = frame.sample(2, x, y, most);
                if frame.rgb {
                    [first, second, third]
                } else {
                    let (cb, cr) = (second - 128.0, third - 128.0);
                    [
                        first + 1.402 * cr,
                        first - 0.344_136 * cb - 0.714_136 * cr,
                        first + 1.772 * cb,
                    ]
                }
            };
            values.push(<[u8; 4]>::of(r, g, b, 255.0));
        }
    }
    Ok(Decoded {
        width: frame.width,
        height: frame.height,
        values,
    })
}

/// The file's components: the first alone, or with `colour` all of an
/// image of three.
fn read(data: &[u8], colour: bool) -> Result<Frame, String> {
    if !data.starts_with(&[0xff, 0xd8]) {
        return Err("the image is no JPEG file".to_owned());
    }
    let mut quant = [[0u16; 64]; 4];
    let mut dc: Vec<Option<Huffman>> = vec![None; 4];
    let mut ac: Vec<Option<Huffman>> = vec![None; 4];
    let mut components: Vec<Component> = Vec::new();
    let (mut width, mut height) = (0usize, 0usize);
    let mut restart_interval = 0usize;
    // The components decoded: the first `wanted`.
    let mut wanted = 1usize;
    let mut planes: Vec<Plane> = Vec::new();
    let mut decoded = false;
    // A progressive file's coefficients of them, and its scans.
    let mut progressive = false;
    let mut coefficients: Vec<Coefficients> = Vec::new();
    let mut scans = 0usize;
    // What the file says of its colours: a JFIF header (luma and chroma) and
    // an Adobe one's transform (0: none, the components are the colours).
    let mut jfif = false;
    let mut transform: Option<u8> = None;
    let table = idct_table();
    let mut at = 2;
    loop {
        // Fill bytes before a marker are allowed.
        while at < data.len() && data[at] == 0xff && data.get(at + 1) == Some(&0xff) {
            at += 1;
        }
        if at + 1 >= data.len() {
            break;
        }
        if data[at] != 0xff {
            return Err(BROKEN.to_owned());
        }
        let marker = data[at + 1];
        at += 2;
        match marker {
            0xd9 => break,
            0xd0..=0xd7 | 0x01 => continue,
            _ => {}
        }
        let length = u16_at(data, at)?;
        let segment = data.get(at + 2..at + length).ok_or(SHORT)?;
        match marker {
            // Quantization tables.
            0xdb => {
                let mut i = 0;
                while i < segment.len() {
                    let precision = segment[i] >> 4;
                    let id = usize::from(segment[i] & 3);
                    i += 1;
                    for (k, q) in quant[id].iter_mut().enumerate() {
                        *q = if precision == 0 {
                            u16::from(*segment.get(i + k).ok_or(SHORT)?)
                        } else {
                            u16::from_be_bytes([
                                *segment.get(i + 2 * k).ok_or(SHORT)?,
                                *segment.get(i + 2 * k + 1).ok_or(SHORT)?,
                            ])
                        };
                    }
                    i += if precision == 0 { 64 } else { 128 };
                }
            }
            // Huffman tables.
            0xc4 => {
                let mut i = 0;
                while i + 17 <= segment.len() {
                    let class = segment[i] >> 4;
                    let id = usize::from(segment[i] & 3);
                    let mut counts = [0u8; 16];
                    counts.copy_from_slice(&segment[i + 1..i + 17]);
                    let total: usize = counts.iter().map(|c| usize::from(*c)).sum();
                    let values = segment.get(i + 17..i + 17 + total).ok_or(SHORT)?.to_vec();
                    let huffman = Huffman::new(&counts, values);
                    if class == 0 {
                        dc[id] = Some(huffman);
                    } else {
                        ac[id] = Some(huffman);
                    }
                    i += 17 + total;
                }
            }
            0xdd => restart_interval = u16_at(segment, 0)?,
            0xe0 if segment.starts_with(b"JFIF\0") => jfif = true,
            0xee if segment.starts_with(b"Adobe") => transform = segment.get(11).copied(),
            // Baseline, extended sequential and progressive frames.
            0xc0..=0xc2 => {
                if !components.is_empty() {
                    return Err(BROKEN.to_owned());
                }
                progressive = marker == 0xc2;
                if segment.len() < 6 {
                    return Err(SHORT.to_owned());
                }
                if segment[0] != 8 {
                    return Err(
                        "a JPEG image of more than 8 bits a sample cannot be read".to_owned()
                    );
                }
                height = u16_at(segment, 1)?;
                width = u16_at(segment, 3)?;
                let count = usize::from(segment[5]);
                if count == 4 {
                    return Err("a CMYK JPEG image cannot be read".to_owned());
                }
                for k in 0..count {
                    let c = segment.get(6 + 3 * k..9 + 3 * k).ok_or(SHORT)?;
                    components.push(Component {
                        id: c[0],
                        h: usize::from(c[1] >> 4).max(1),
                        v: usize::from(c[1] & 15).max(1),
                        quant: usize::from(c[2] & 3),
                    });
                }
                if components.is_empty() {
                    return Err(BROKEN.to_owned());
                }
                check_size(width as u64, height as u64)?;
                if colour && components.len() == 3 {
                    wanted = 3;
                }
            }
            0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => {
                return Err("a JPEG image of this coding cannot be read".to_owned());
            }
            // Start of scan.
            0xda => {
                if components.is_empty() {
                    return Err("the JPEG file has no frame header".to_owned());
                }
                let count = usize::from(*segment.first().ok_or(SHORT)?);
                let mut scan: Vec<(usize, usize, usize)> = Vec::new();
                for k in 0..count {
                    let s = segment.get(1 + 2 * k..3 + 2 * k).ok_or(SHORT)?;
                    let index = components.iter().position(|c| c.id == s[0]).ok_or(BROKEN)?;
                    scan.push((index, usize::from(s[1] >> 4), usize::from(s[1] & 15)));
                }
                let start = at + length;
                let h_max = components.iter().map(|c| c.h).max().unwrap_or(1);
                let v_max = components.iter().map(|c| c.v).max().unwrap_or(1);
                let mcu_x = width.div_ceil(8 * h_max);
                let mcu_y = height.div_ceil(8 * v_max);
                if planes.is_empty() {
                    planes = components[..wanted]
                        .iter()
                        .enumerate()
                        .map(|(k, c)| {
                            let width = mcu_x * c.h * 8;
                            // (A chroma no scan gives is no colour.)
                            let empty = if k == 0 { 0.0 } else { 128.0 };
                            Plane {
                                samples: vec![empty; width * mcu_y * c.v * 8],
                                width,
                            }
                        })
                        .collect();
                }
                scans += 1;
                if progressive && scans > MOST_SCANS {
                    return Err(BROKEN.to_owned());
                }
                if progressive && scan.iter().any(|s| s.0 < wanted) {
                    if coefficients.is_empty() {
                        coefficients = components[..wanted]
                            .iter()
                            .map(|c| {
                                let across = mcu_x * c.h;
                                Coefficients {
                                    values: vec![0; across * mcu_y * c.v * 64],
                                    across,
                                }
                            })
                            .collect();
                    }
                    let part = segment.get(1 + 2 * count..4 + 2 * count).ok_or(SHORT)?;
                    let ends = progressive_scan(
                        data,
                        start,
                        &scan,
                        &components,
                        (mcu_x, mcu_y, h_max, v_max, width, height),
                        (&dc, &ac),
                        restart_interval,
                        ScanPart {
                            first: usize::from(part[0]),
                            last: usize::from(part[1]),
                            refines: part[2] >> 4 != 0,
                            low: u32::from(part[2] & 15),
                        },
                        &mut coefficients,
                    )?;
                    at = next_marker(data, ends);
                    decoded |= scan.iter().any(|s| s.0 == 0);
                } else if scan.iter().any(|s| s.0 < wanted) {
                    let ends = scan_blocks(
                        data,
                        start,
                        &scan,
                        &components,
                        (mcu_x, mcu_y, h_max, v_max, width, height),
                        &quant,
                        (&dc, &ac),
                        restart_interval,
                        &table,
                        &mut planes,
                    )?;
                    at = next_marker(data, ends);
                    decoded |= scan.iter().any(|s| s.0 == 0);
                } else {
                    at = next_marker(data, start);
                }
                continue;
            }
            _ => {}
        }
        at += length;
    }
    if !decoded {
        return Err("the JPEG file has no image data".to_owned());
    }
    if progressive {
        let mut coef = [0.0f32; 64];
        let mut samples = [0.0f32; 64];
        for ((c, plane), of) in components.iter().zip(&mut planes).zip(&coefficients) {
            let q = &quant[c.quant];
            for (n, block) in of.values.as_chunks::<64>().0.iter().enumerate() {
                for (k, &place) in ZIGZAG.iter().enumerate() {
                    coef[place] = f32::from(block[place]) * f32::from(q[k]);
                }
                idct(&coef, &table, &mut samples);
                let (bx, by) = (n % of.across, n / of.across);
                for y in 0..8 {
                    let row = (by * 8 + y) * plane.width + bx * 8;
                    plane.samples[row..row + 8].copy_from_slice(&samples[y * 8..y * 8 + 8]);
                }
            }
        }
    }
    let rgb = !jfif
        && match transform {
            Some(transform) => transform == 0,
            None => components.iter().map(|c| c.id).eq(*b"RGB"),
        };
    Ok(Frame {
        width,
        height,
        components,
        planes,
        rgb,
    })
}

/// One scan's blocks decoded; those of the components `planes` holds (the
/// first ones) transformed into them. Returns where the scan's bits were
/// left.
#[allow(clippy::too_many_arguments)]
fn scan_blocks(
    data: &[u8],
    start: usize,
    scan: &[(usize, usize, usize)],
    components: &[Component],
    frame: (usize, usize, usize, usize, usize, usize),
    quant: &[[u16; 64]; 4],
    tables: (&[Option<Huffman>], &[Option<Huffman>]),
    restart_interval: usize,
    table: &[[f32; 8]; 8],
    planes: &mut [Plane],
) -> Result<usize, String> {
    let (mcu_x, mcu_y, h_max, v_max, width, height) = frame;
    let (dc, ac) = tables;
    let mut bits = Bits::new(data, start);
    let mut predictors = vec![0i32; scan.len()];
    let mut coef = [0.0f32; 64];
    let mut samples = [0.0f32; 64];
    let mut block = |bits: &mut Bits<'_>,
                     s: usize,
                     predictors: &mut [i32],
                     place: Option<(usize, usize)>|
     -> Result<(), String> {
        let (index, dc_id, ac_id) = scan[s];
        let dc_table = dc[dc_id].as_ref().ok_or(BROKEN)?;
        let ac_table = ac[ac_id].as_ref().ok_or(BROKEN)?;
        let q = &quant[components[index].quant];
        coef.fill(0.0);
        let t = dc_table.decode(bits)?;
        predictors[s] += bits.receive_extend(t);
        coef[0] = predictors[s] as f32 * f32::from(q[0]);
        let mut k = 1;
        while k < 64 {
            let rs = ac_table.decode(bits)?;
            let (r, size) = (usize::from(rs >> 4), rs & 15);
            if size == 0 {
                if r == 15 {
                    k += 16;
                    continue;
                }
                break;
            }
            k += r;
            if k > 63 {
                return Err(BROKEN.to_owned());
            }
            coef[ZIGZAG[k]] = bits.receive_extend(size) as f32 * f32::from(q[k]);
            k += 1;
        }
        if let (Some(plane), Some((bx, by))) = (planes.get_mut(index), place) {
            idct(&coef, table, &mut samples);
            for y in 0..8 {
                let row = (by * 8 + y) * plane.width + bx * 8;
                if row + 8 <= plane.samples.len() {
                    plane.samples[row..row + 8].copy_from_slice(&samples[y * 8..y * 8 + 8]);
                }
            }
        }
        Ok(())
    };
    let mut done = 0usize;
    let restart = |bits: &mut Bits<'_>, predictors: &mut [i32], done: usize, last: bool| {
        if restart_interval > 0 && done.is_multiple_of(restart_interval) && !last {
            bits.restart();
            predictors.fill(0);
        }
    };
    if scan.len() == 1 {
        let c = &components[scan[0].0];
        let across = (width * c.h).div_ceil(h_max).div_ceil(8);
        let down = (height * c.v).div_ceil(v_max).div_ceil(8);
        let total = across * down;
        for by in 0..down {
            for bx in 0..across {
                block(&mut bits, 0, &mut predictors, Some((bx, by)))?;
                done += 1;
                restart(&mut bits, &mut predictors, done, done == total);
            }
        }
    } else {
        let total = mcu_x * mcu_y;
        for my in 0..mcu_y {
            for mx in 0..mcu_x {
                for (s, &(index, _, _)) in scan.iter().enumerate() {
                    let c = &components[index];
                    for v in 0..c.v {
                        for h in 0..c.h {
                            let place = (mx * c.h + h, my * c.v + v);
                            block(&mut bits, s, &mut predictors, Some(place))?;
                        }
                    }
                }
                done += 1;
                restart(&mut bits, &mut predictors, done, done == total);
            }
        }
    }
    Ok(bits.at)
}

/// Which part of the coefficients a progressive scan holds (T.81 G.1.1):
/// `first` to `last` in the zig-zag order, their bits from `low` up, or
/// only the bit `low` where it `refines` what earlier scans gave.
#[derive(Debug, Clone, Copy)]
struct ScanPart {
    first: usize,
    last: usize,
    refines: bool,
    low: u32,
}

/// One scan of a progressive file read into the coefficients of the
/// components `coefficients` holds (the first ones). Returns where the
/// scan's bits were left.
#[allow(clippy::too_many_arguments)]
fn progressive_scan(
    data: &[u8],
    start: usize,
    scan: &[(usize, usize, usize)],
    components: &[Component],
    frame: (usize, usize, usize, usize, usize, usize),
    tables: (&[Option<Huffman>], &[Option<Huffman>]),
    restart_interval: usize,
    part: ScanPart,
    coefficients: &mut [Coefficients],
) -> Result<usize, String> {
    let (mcu_x, mcu_y, h_max, v_max, width, height) = frame;
    let (dc, ac) = tables;
    // The mean values go in scans of their own; only those hold several
    // components.
    let mean = part.first == 0;
    if part.last > 63
        || part.first > part.last
        || part.low > 13
        || (mean && part.last != 0)
        || (!mean && scan.len() != 1)
    {
        return Err(BROKEN.to_owned());
    }
    let mut bits = Bits::new(data, start);
    let mut predictors = vec![0i32; scan.len()];
    // Blocks left that have no more coefficients in this scan.
    let mut empty = 0u32;
    let mut block = |bits: &mut Bits<'_>,
                     s: usize,
                     predictors: &mut [i32],
                     empty: &mut u32,
                     (bx, by): (usize, usize)|
     -> Result<(), String> {
        let (index, dc_id, ac_id) = scan[s];
        let mut other = [0i16; 64];
        let coef: &mut [i16] = match coefficients.get_mut(index) {
            Some(of) => {
                let from = (by * of.across + bx) * 64;
                of.values.get_mut(from..from + 64).ok_or(BROKEN)?
            }
            None => &mut other,
        };
        if mean {
            if part.refines {
                if bits.bit() == 1 {
                    coef[0] |= 1 << part.low;
                }
            } else {
                let t = dc.get(dc_id).and_then(Option::as_ref).ok_or(BROKEN)?;
                let size = t.decode(bits)?;
                predictors[s] = predictors[s].wrapping_add(bits.receive_extend(size));
                coef[0] = (predictors[s] << part.low) as i16;
            }
            return Ok(());
        }
        let table = ac.get(ac_id).and_then(Option::as_ref).ok_or(BROKEN)?;
        if part.refines {
            refine(bits, table, coef, part, empty)
        } else {
            if *empty > 0 {
                *empty -= 1;
                return Ok(());
            }
            let mut k = part.first;
            while k <= part.last {
                let rs = table.decode(bits)?;
                let (run, size) = (usize::from(rs >> 4), rs & 15);
                if size == 0 {
                    if run < 15 {
                        *empty = (1 << run) + bits.bits(run as u32) - 1;
                        break;
                    }
                    k += 16;
                    continue;
                }
                k += run;
                if k > part.last {
                    return Err(BROKEN.to_owned());
                }
                coef[ZIGZAG[k]] = (bits.receive_extend(size) << part.low) as i16;
                k += 1;
            }
            Ok(())
        }
    };
    let mut done = 0usize;
    let restart =
        |bits: &mut Bits<'_>, predictors: &mut [i32], empty: &mut u32, done: usize, last: bool| {
            if restart_interval > 0 && done.is_multiple_of(restart_interval) && !last {
                bits.restart();
                predictors.fill(0);
                *empty = 0;
            }
        };
    if scan.len() == 1 {
        let c = &components[scan[0].0];
        let across = (width * c.h).div_ceil(h_max).div_ceil(8);
        let down = (height * c.v).div_ceil(v_max).div_ceil(8);
        let total = across * down;
        for by in 0..down {
            for bx in 0..across {
                block(&mut bits, 0, &mut predictors, &mut empty, (bx, by))?;
                done += 1;
                restart(&mut bits, &mut predictors, &mut empty, done, done == total);
            }
        }
    } else {
        let total = mcu_x * mcu_y;
        for my in 0..mcu_y {
            for mx in 0..mcu_x {
                for (s, &(index, _, _)) in scan.iter().enumerate() {
                    let c = &components[index];
                    for v in 0..c.v {
                        for h in 0..c.h {
                            let place = (mx * c.h + h, my * c.v + v);
                            block(&mut bits, s, &mut predictors, &mut empty, place)?;
                        }
                    }
                }
                done += 1;
                restart(&mut bits, &mut predictors, &mut empty, done, done == total);
            }
        }
    }
    Ok(bits.at)
}

/// A block of a scan that refines coefficients by one bit (T.81 G.1.2.3):
/// those not zero get the bit, and new ones stand between them.
fn refine(
    bits: &mut Bits<'_>,
    table: &Huffman,
    coef: &mut [i16],
    part: ScanPart,
    empty: &mut u32,
) -> Result<(), String> {
    let one = 1i16 << part.low;
    let better = |bits: &mut Bits<'_>, c: &mut i16| {
        if bits.bit() == 1 && *c & one == 0 {
            *c = c.wrapping_add(if *c > 0 { one } else { -one });
        }
    };
    let mut k = part.first;
    if *empty == 0 {
        while k <= part.last {
            let rs = table.decode(bits)?;
            let (mut run, size) = (rs >> 4, rs & 15);
            let mut new = 0;
            if size != 0 {
                new = if bits.bit() == 1 { one } else { -one };
            } else if run < 15 {
                *empty = (1 << run) + bits.bits(u32::from(run));
                break;
            }
            while k <= part.last {
                let c = &mut coef[ZIGZAG[k]];
                k += 1;
                if *c != 0 {
                    better(bits, c);
                } else if run == 0 {
                    *c = new;
                    break;
                } else {
                    run -= 1;
                }
            }
        }
    }
    if *empty > 0 {
        for &place in &ZIGZAG[k..=part.last] {
            if coef[place] != 0 {
                better(bits, &mut coef[place]);
            }
        }
        *empty -= 1;
    }
    Ok(())
}
