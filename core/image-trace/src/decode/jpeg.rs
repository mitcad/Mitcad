// SPDX-License-Identifier: MIT
//! Baseline and progressive JPEG files (ITU T.81, Huffman coding, 8-bit
//! samples): only the first component (the luma, or the grey of a grey
//! image) is transformed back to pixels; the others are read past.
//! Restart markers are followed. A progressive file's scans (mitcad#6169)
//! are gathered into the first component's coefficients, transformed at the
//! end. Lossless, arithmetic-coded, 12-bit and four-component (CMYK) files
//! are refused in words.

use super::check_size;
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

pub(super) fn decode(data: &[u8]) -> Result<Grey, String> {
    if !data.starts_with(&[0xff, 0xd8]) {
        return Err("the image is no JPEG file".to_owned());
    }
    let mut quant = [[0u16; 64]; 4];
    let mut dc: Vec<Option<Huffman>> = vec![None; 4];
    let mut ac: Vec<Option<Huffman>> = vec![None; 4];
    let mut components: Vec<Component> = Vec::new();
    let (mut width, mut height) = (0usize, 0usize);
    let mut restart_interval = 0usize;
    // The first component's samples, block by block.
    let mut plane: Vec<f32> = Vec::new();
    let mut plane_width = 0usize;
    let mut decoded = false;
    // A progressive file's coefficients of the first component, 64 a block
    // (natural order, not yet multiplied by the quantizers), and its scans.
    let mut progressive = false;
    let mut coefficients: Vec<i16> = Vec::new();
    let mut scans = 0usize;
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
                if plane.is_empty() {
                    plane_width = mcu_x * components[0].h * 8;
                    plane = vec![0.0; plane_width * mcu_y * components[0].v * 8];
                }
                scans += 1;
                if progressive && scans > MOST_SCANS {
                    return Err(BROKEN.to_owned());
                }
                if progressive && scan.iter().any(|s| s.0 == 0) {
                    let across = mcu_x * components[0].h;
                    if coefficients.is_empty() {
                        coefficients = vec![0; across * mcu_y * components[0].v * 64];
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
                        (&mut coefficients, across),
                    )?;
                    at = next_marker(data, ends);
                    decoded = true;
                } else if scan.iter().any(|s| s.0 == 0) {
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
                        (&mut plane, plane_width),
                    )?;
                    at = next_marker(data, ends);
                    decoded = true;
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
    let first = &components[0];
    if progressive {
        let across = plane_width / 8;
        let q = &quant[first.quant];
        let mut coef = [0.0f32; 64];
        let mut samples = [0.0f32; 64];
        for (n, block) in coefficients.as_chunks::<64>().0.iter().enumerate() {
            for (k, &place) in ZIGZAG.iter().enumerate() {
                coef[place] = f32::from(block[place]) * f32::from(q[k]);
            }
            idct(&coef, &table, &mut samples);
            let (bx, by) = (n % across, n / across);
            for y in 0..8 {
                let row = (by * 8 + y) * plane_width + bx * 8;
                plane[row..row + 8].copy_from_slice(&samples[y * 8..y * 8 + 8]);
            }
        }
    }
    let h_max = components.iter().map(|c| c.h).max().unwrap_or(1);
    let v_max = components.iter().map(|c| c.v).max().unwrap_or(1);
    let mut values = vec![1.0f32; width * height];
    for y in 0..height {
        let py = y * first.v / v_max;
        for x in 0..width {
            let px = x * first.h / h_max;
            values[y * width + x] = plane[py * plane_width + px] / 255.0;
        }
    }
    Ok(Grey {
        width,
        height,
        values,
    })
}

/// One scan's blocks decoded; the first component's transformed into
/// `plane`. Returns where the scan's bits were left.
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
    out: (&mut [f32], usize),
) -> Result<usize, String> {
    let (mcu_x, mcu_y, h_max, v_max, width, height) = frame;
    let (dc, ac) = tables;
    let (plane, plane_width) = out;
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
        if let (0, Some((bx, by))) = (index, place) {
            idct(&coef, table, &mut samples);
            for y in 0..8 {
                let row = (by * 8 + y) * plane_width + bx * 8;
                if row + 8 <= plane.len() {
                    plane[row..row + 8].copy_from_slice(&samples[y * 8..y * 8 + 8]);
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

/// One scan of a progressive file read into the first component's
/// coefficients (`out`: they and the number of blocks across). Returns
/// where the scan's bits were left.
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
    out: (&mut [i16], usize),
) -> Result<usize, String> {
    let (mcu_x, mcu_y, h_max, v_max, width, height) = frame;
    let (dc, ac) = tables;
    let (coefficients, across_blocks) = out;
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
        let from = (by * across_blocks + bx) * 64;
        let coef: &mut [i16] = if index == 0 {
            coefficients.get_mut(from..from + 64).ok_or(BROKEN)?
        } else {
            &mut other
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
