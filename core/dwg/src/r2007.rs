// SPDX-License-Identifier: MIT
//! The R2007 container (the specification's chapter 5): the file header at
//! 0x80 and the system pages (the page map and the section map) are
//! Reed-Solomon coded (255, 239) and interleaved, the data pages coded
//! (255, 251), interleaved or not; pages are compressed with the R2007
//! variant of LZ77 ([`decompress`]).
//!
//! The coding is systematic: the data bytes stand as they are with parity
//! bytes after them, so a file read without errors needs no decoding, only
//! the blocks put back in order. The reader does not correct errors.
//!
//! [`assemble`] writes R2007's own container: its codes ([`Code`]), its
//! pages' checksums ([`data_checksum`]) and its 64-bit CRCs ([`data_crc`],
//! [`header_crc`]) as the format's own drawings have them, checked by
//! [`check`].

use std::collections::BTreeMap;

use crate::DwgError;
use crate::classes::Class;
use crate::container::{self, Sections};
use crate::header::HeaderVars;

fn corrupt(msg: impl Into<String>) -> DwgError {
    DwgError::Corrupt(format!("R2007 container: {}", msg.into()))
}

fn u64_at(b: &[u8], at: usize) -> Result<u64, DwgError> {
    container::span(b, at, 8)
        .map(|s| u64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]))
        .ok_or_else(|| corrupt(format!("data ends before byte {}", at.saturating_add(8))))
}

fn u32_at(b: &[u8], at: usize) -> Result<u32, DwgError> {
    container::span(b, at, 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or_else(|| {
            corrupt(format!(
                "the file ends before byte {}",
                at.saturating_add(4)
            ))
        })
}

/// The bytes `len` from `at` in the file, after its 0x480 bytes of meta
/// data and file header (`at` and `len` are fields of the file).
fn page_bytes(file: &[u8], at: usize, len: usize) -> Option<&[u8]> {
    container::span(file, at.checked_add(0x480)?, len)
}

/// The data bytes of `blocks` Reed-Solomon code words of (255, `k`):
/// interleaved (byte j of block b at j * blocks + b) or one after another.
fn rs_data(coded: &[u8], blocks: usize, k: usize, interleaved: bool) -> Result<Vec<u8>, DwgError> {
    // `blocks` comes from a size the file gives: the products are checked
    // (wrapped, a huge count could pass the length test).
    let fits = blocks
        .checked_mul(255)
        .is_some_and(|coded_len| coded.len() >= coded_len);
    if !fits || k > 255 {
        return Err(corrupt("a coded page ends early"));
    }
    let mut out = Vec::with_capacity(blocks * k);
    if interleaved {
        for b in 0..blocks {
            for j in 0..k {
                out.push(coded[j * blocks + b]);
            }
        }
    } else {
        out.extend_from_slice(&coded[..blocks * k]);
    }
    Ok(out)
}

/// Codes data for the test files: blocks of `k` bytes (the last padded
/// with zeros), parity bytes left zero (the reader does not check them).
fn rs_code(data: &[u8], k: usize, interleaved: bool) -> Vec<u8> {
    let blocks = data.len().div_ceil(k).max(1);
    let mut padded = data.to_vec();
    padded.resize(blocks * k, 0);
    let mut out = vec![0u8; blocks * 255];
    for b in 0..blocks {
        for j in 0..k {
            let at = if interleaved {
                j * blocks + b
            } else {
                b * k + j
            };
            out[at] = padded[b * k + j];
        }
    }
    out
}

/// The order a literal run's bytes are written in: for a run of 1 to 32
/// bytes, (count, source index) pieces copied one after another. Within a
/// run, pieces of 2 and 3 bytes are reversed and the halves of a 16-byte
/// piece swapped (mitcad#563: they were copied as stored, which garbled
/// runs of 7, 11, 15 and 18 to 32 bytes).
fn literal_pieces(n: usize) -> &'static [(usize, usize)] {
    match n {
        1 => &[(1, 0)],
        2 => &[(1, 1), (1, 0)],
        3 => &[(1, 2), (1, 1), (1, 0)],
        4 => &[(4, 0)],
        5 => &[(1, 4), (4, 0)],
        6 => &[(1, 5), (4, 1), (1, 0)],
        7 => &[(1, 6), (1, 5), (4, 1), (1, 0)],
        8 => &[(8, 0)],
        9 => &[(1, 8), (8, 0)],
        10 => &[(1, 9), (8, 1), (1, 0)],
        11 => &[(1, 10), (1, 9), (8, 1), (1, 0)],
        12 => &[(4, 8), (8, 0)],
        13 => &[(1, 12), (4, 8), (8, 0)],
        14 => &[(1, 13), (4, 9), (8, 1), (1, 0)],
        15 => &[(1, 14), (1, 13), (4, 9), (8, 1), (1, 0)],
        16 => &[(8, 8), (8, 0)],
        17 => &[(8, 9), (1, 8), (8, 0)],
        18 => &[(1, 17), (8, 9), (8, 1), (1, 0)],
        19 => &[(1, 18), (1, 17), (1, 16), (8, 8), (8, 0)],
        20 => &[(4, 16), (8, 8), (8, 0)],
        21 => &[(1, 20), (4, 16), (8, 8), (8, 0)],
        22 => &[(1, 21), (1, 20), (4, 16), (8, 8), (8, 0)],
        23 => &[(1, 22), (1, 21), (1, 20), (4, 16), (8, 8), (8, 0)],
        24 => &[(8, 16), (8, 8), (8, 0)],
        25 => &[(8, 17), (1, 16), (8, 8), (8, 0)],
        26 => &[(1, 25), (8, 17), (1, 16), (8, 8), (8, 0)],
        27 => &[(1, 26), (1, 25), (8, 17), (1, 16), (8, 8), (8, 0)],
        28 => &[(4, 24), (8, 16), (8, 8), (8, 0)],
        29 => &[(1, 28), (4, 24), (8, 16), (8, 8), (8, 0)],
        30 => &[(1, 29), (1, 28), (4, 24), (8, 16), (8, 8), (8, 0)],
        31 => &[(1, 30), (4, 26), (8, 18), (8, 10), (8, 2), (1, 1), (1, 0)],
        _ => &[(8, 24), (8, 16), (8, 8), (8, 0)],
    }
}

/// Copies a literal run of `n` bytes from `src` in the run's byte order.
fn copy_literals(src: &[u8], out: &mut Vec<u8>, n: usize) {
    let mut at = 0;
    while at < n {
        let chunk = (n - at).min(32);
        for &(count, index) in literal_pieces(chunk) {
            out.extend_from_slice(&src[at + index..at + index + count]);
        }
        at += chunk;
    }
}

/// The run's bytes as stored, from the bytes as they read.
fn store_literals(data: &[u8], out: &mut Vec<u8>) {
    let mut at = 0;
    while at < data.len() {
        let chunk = (data.len() - at).min(32);
        let mut stored = vec![0u8; chunk];
        let mut k = 0;
        for &(count, index) in literal_pieces(chunk) {
            stored[index..index + count].copy_from_slice(&data[at + k..at + k + count]);
            k += count;
        }
        out.extend(stored);
        at += chunk;
    }
}

struct Input<'a> {
    src: &'a [u8],
    i: usize,
}

impl Input<'_> {
    fn byte(&mut self) -> Result<u8, DwgError> {
        let b = *self
            .src
            .get(self.i)
            .ok_or_else(|| corrupt("compressed data ends early"))?;
        self.i += 1;
        Ok(b)
    }

    /// A literal run's length from its opcode (0 to 15).
    fn literal_length(&mut self, op: u8) -> Result<usize, DwgError> {
        let mut length = usize::from(op) + 8;
        if length == 0x17 {
            let n = usize::from(self.byte()?);
            length += n;
            if n == 0xff {
                loop {
                    let n = usize::from(self.byte()?) | usize::from(self.byte()?) << 8;
                    length += n;
                    if n != 0xffff {
                        break;
                    }
                }
            }
        }
        Ok(length)
    }

    /// A copy's source offset and length, and the opcode whose low three
    /// bits count the literals after it.
    fn instruction(&mut self, mut op: u8) -> Result<(usize, usize, u8), DwgError> {
        let (offset, length);
        match op >> 4 {
            0 => {
                let l = usize::from(op & 0xf) + 0x13;
                let o = usize::from(self.byte()?);
                op = self.byte()?;
                length = (usize::from(op >> 3) & 0x10) + l;
                offset = (usize::from(op & 0x78) << 5) + 1 + o;
            }
            1 => {
                length = usize::from(op & 0xf) + 3;
                let o = usize::from(self.byte()?);
                op = self.byte()?;
                offset = (usize::from(op & 0xf8) << 5) + 1 + o;
            }
            2 => {
                let mut o = usize::from(self.byte()?);
                o |= usize::from(self.byte()?) << 8;
                let mut l = usize::from(op & 7);
                if op & 8 == 0 {
                    op = self.byte()?;
                    l += usize::from(op & 0xf8);
                } else {
                    o += 1;
                    l += usize::from(self.byte()?) << 3;
                    op = self.byte()?;
                    l += (usize::from(op & 0xf8) << 8) + 0x100;
                }
                offset = o;
                length = l;
            }
            _ => {
                length = usize::from(op >> 4);
                let o = usize::from(op & 15);
                op = self.byte()?;
                offset = (usize::from(op & 0xf8) << 1) + o + 1;
            }
        }
        Ok((offset, length, op))
    }
}

/// Decompresses R2007 data into `size` bytes (zeros after the data).
pub fn decompress(src: &[u8], size: usize) -> Result<Vec<u8>, DwgError> {
    let mut out = decompress_bounded(src, size)?;
    out.resize(size, 0);
    Ok(out)
}

/// Decompresses R2007 data into at most `size` bytes, without zeros after
/// the data: memory as the data needs, whatever size the file claims.
fn decompress_bounded(src: &[u8], size: usize) -> Result<Vec<u8>, DwgError> {
    // Sized from the data, not from `size` (a field of the file).
    let mut out: Vec<u8> = Vec::with_capacity(size.min(src.len().saturating_mul(4)));
    decompress_into(src, size, &mut out)?;
    Ok(out)
}

/// Decompresses R2007 data as far as it decodes (Recover, mitcad#5325):
/// the output written before the first fault (of a literal run the data
/// ends in, its whole 32-byte pieces), and whether the data decoded to its
/// end.
pub(crate) fn decompress_partial(src: &[u8], size: usize) -> (Vec<u8>, bool) {
    let mut out: Vec<u8> = Vec::with_capacity(size.min(src.len().saturating_mul(4)));
    let whole = decompress_into(src, size, &mut out).is_ok();
    (out, whole)
}

fn decompress_into(src: &[u8], size: usize, out: &mut Vec<u8>) -> Result<(), DwgError> {
    let mut input = Input { src, i: 0 };
    let mut length = 0;
    // An opcode 0x2X first: two bytes after it, then the byte whose low
    // three bits count the first literals (mitcad#563: read from the byte
    // before it, a stream that starts so went wrong at its first copy).
    if src.first().is_some_and(|op| op & 0xf0 == 0x20) {
        input.i = 4;
        length = usize::from(
            *src.get(3)
                .ok_or_else(|| corrupt("compressed data ends early"))?
                & 7,
        );
    }
    let mut pending: Option<u8> = None;
    while input.i < src.len() || pending.is_some() {
        if length == 0 {
            let op = match pending.take() {
                Some(op) => op,
                None => input.byte()?,
            };
            length = input.literal_length(op)?;
        }
        let end = input.i.saturating_add(length);
        if out.len().saturating_add(length) > size {
            return Err(corrupt("a literal run past the end"));
        }
        if end > src.len() {
            // Data that ends inside the run (a page cut short): the run's
            // whole 32-byte pieces there are, each in its order.
            let whole = (src.len() - input.i) / 32 * 32;
            copy_literals(&src[input.i..input.i + whole], out, whole);
            return Err(corrupt("a literal run past the end"));
        }
        copy_literals(&src[input.i..end], out, length);
        input.i = end;
        if input.i >= src.len() {
            break;
        }
        // Copies from the output, until literals follow.
        let mut op = input.byte()?;
        loop {
            let (offset, count, next) = input.instruction(op)?;
            if offset > out.len() || offset == 0 || out.len() + count > size {
                return Err(corrupt("a copy out of range"));
            }
            let start = out.len() - offset;
            for k in 0..count {
                let b = out[start + k];
                out.push(b);
            }
            length = usize::from(next & 7);
            if length != 0 || input.i >= src.len() {
                break;
            }
            op = input.byte()?;
            if op >> 4 == 0 {
                pending = Some(op);
                break;
            }
            if op >> 4 == 15 {
                op &= 15;
            }
        }
    }
    Ok(())
}

/// Compresses data for the test files: literal runs and short copies from
/// up to 496 bytes back (the instructions of opcodes 0x30 to 0xEF).
pub fn compress(data: &[u8]) -> Vec<u8> {
    compress_until(data, data.len())
}

/// [`compress`], the bytes from `cutoff` on as literals (no copies).
fn compress_until(data: &[u8], cutoff: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    let mut literal_start = 0;
    // The pending copy's second byte, whose low bits count the literals
    // after it (up to 7).
    let mut last_copy_byte: Option<usize> = None;
    let flush = |out: &mut Vec<u8>, last: Option<usize>, lits: &[u8]| {
        if lits.is_empty() {
            return;
        }
        match last {
            Some(at) if lits.len() <= 7 => out[at] |= lits.len() as u8,
            _ => {
                let n = lits.len().max(8);
                if n - 8 < 15 {
                    out.push((n - 8) as u8);
                } else {
                    out.push(15);
                    let mut rest = n - 0x17;
                    if rest < 0xff {
                        out.push(rest as u8);
                    } else {
                        out.push(0xff);
                        rest -= 0xff;
                        while rest >= 0xffff {
                            out.extend_from_slice(&0xffffu16.to_le_bytes());
                            rest -= 0xffff;
                        }
                        out.extend_from_slice(&(rest as u16).to_le_bytes());
                    }
                }
            }
        }
        store_literals(lits, out);
    };
    while i < data.len() {
        // The stream starts with a run of at least 8 literals.
        if i < 8 || i >= cutoff {
            i += 1;
            continue;
        }
        // The longest match of 3 to 14 bytes (an opcode of 0xF0 and up
        // means another instruction after a copy), 1 to 496 back.
        let mut best = (0, 0);
        for offset in 1..=i.min(496) {
            let mut n = 0;
            while n < 14 && i + n < data.len() && data[i + n - offset] == data[i + n] {
                n += 1;
            }
            if n > best.0 {
                best = (n, offset);
            }
        }
        if best.0 >= 3 {
            let lits = &data[literal_start..i];
            flush(&mut out, last_copy_byte, lits);
            let (n, offset) = best;
            let o = offset - 1;
            out.push((n as u8) << 4 | (o & 15) as u8);
            out.push((((o >> 4) & 0x1f) << 3) as u8);
            last_copy_byte = Some(out.len() - 1);
            i += n;
            literal_start = i;
        } else {
            i += 1;
        }
    }
    let lits = &data[literal_start..];
    if last_copy_byte.is_none() {
        // Only literals: one run of at least 8 bytes.
        let mut padded = lits.to_vec();
        padded.resize(lits.len().max(8), 0);
        flush(&mut out, None, &padded);
    } else {
        flush(&mut out, last_copy_byte, lits);
    }
    out
}

/// A system page at `at` from the pages' start (0x480): its data repeated
/// `factor` times, coded (255, 239) and interleaved, compressed when
/// `compressed < uncompressed`.
fn system_page(
    file: &[u8],
    at: usize,
    compressed: usize,
    uncompressed: usize,
    factor: usize,
) -> Result<Vec<u8>, DwgError> {
    if uncompressed > container::size_limit(file) {
        return Err(corrupt(format!(
            "a system page claims {uncompressed} bytes from a file of {}",
            file.len()
        )));
    }
    let blocks = compressed
        .div_ceil(8)
        .checked_mul(8)
        .and_then(|aligned| aligned.checked_mul(factor.max(1)))
        .map(|n| n.div_ceil(239));
    let coded = blocks
        .and_then(|blocks| page_bytes(file, at, blocks.checked_mul(255)?))
        .ok_or_else(|| corrupt("a system page past the end"))?;
    let blocks = coded.len() / 255;
    let data = rs_data(coded, blocks, 239, true)?;
    let data = &data[..compressed.min(data.len())];
    if compressed < uncompressed {
        decompress(data, uncompressed)
    } else {
        Ok(data[..uncompressed.min(data.len())].to_vec())
    }
}

/// The file header's data (0x110 bytes) from its first copy at 0x80: three
/// code words (255, 239), interleaved, whose data starts with 0x20 bytes
/// (the data's size at 0x18, negative when it is not compressed).
fn file_header(file: &[u8]) -> Result<Vec<u8>, DwgError> {
    file_header_at(file, 0x80)
}

/// [`file_header`] from the copy at `at` (the first at 0x80, the last in
/// the file's last 0x400 bytes: Recover, mitcad#5325).
pub(crate) fn file_header_at(file: &[u8], at: usize) -> Result<Vec<u8>, DwgError> {
    let coded = container::span(file, at, 3 * 255).ok_or_else(|| corrupt("no file header"))?;
    let h = rs_data(coded, 3, 239, true)?;
    let compressed = i32::from_le_bytes([h[0x18], h[0x19], h[0x1a], h[0x1b]]);
    if compressed < 0 {
        let end = 0x20 + compressed.unsigned_abs() as usize;
        let data = h
            .get(0x20..end)
            .ok_or_else(|| corrupt("the file header data runs past its page"))?;
        Ok(data.to_vec())
    } else {
        let end = (0x20 + compressed as usize).min(h.len());
        decompress(&h[0x20..end], 0x110)
    }
}

/// Reads the sections of an R2007 file.
pub fn read(file: &[u8]) -> Result<Sections, DwgError> {
    let security = u32_at(file, 0x18)?;
    if security & 1 != 0 {
        return Err(DwgError::Unsupported(
            "a drawing saved with a password (its data is encrypted)".into(),
        ));
    }
    let header = file_header(file)?;
    let g = |at: usize| u64_at(&header, at).map(|v| v as usize);
    let page_map = system_page(file, g(0x38)?, g(0x50)?, g(0x58)?, g(0x18)?)?;
    // The page map: sizes and ids; pages follow each other from 0x480.
    let mut pages: BTreeMap<i64, (usize, usize)> = BTreeMap::new();
    let mut offset = 0usize;
    for pair in page_map.as_chunks::<16>().0 {
        let size = u64_at(pair, 0)? as usize;
        let id = u64_at(pair, 8)? as i64;
        pages.insert(id.abs(), (offset, size));
        offset = offset.saturating_add(size);
    }
    let section_map_id = g(0xc0)? as i64;
    let (map_at, _) = *pages
        .get(&section_map_id)
        .ok_or_else(|| corrupt("the page map has no section map page"))?;
    let map = system_page(file, map_at, g(0xb0)?, g(0xc8)?, g(0xd8)?)?;

    let mut s = Sections {
        maintenance: *file.get(11).unwrap_or(&0),
        codepage: u16::from_le_bytes([
            *file.get(0x13).unwrap_or(&0),
            *file.get(0x14).unwrap_or(&0),
        ]),
        ..Default::default()
    };
    // No section or page holds more than this (a size claimed beyond it
    // would only allocate).
    let limit = container::size_limit(file);
    let mut at = 0;
    while at + 0x40 <= map.len() {
        let size = u64_at(&map, at)? as usize;
        let max = u64_at(&map, at + 8)? as usize;
        let encrypted = u64_at(&map, at + 0x10)?;
        let name_length = u64_at(&map, at + 0x20)? as usize;
        let encoding = u64_at(&map, at + 0x30)?;
        let count = u64_at(&map, at + 0x38)? as usize;
        if name_length > 512 || count > 1 << 20 {
            return Err(corrupt("a section map entry out of range"));
        }
        // The name in UTF-16, its length in bytes with the terminating zero
        // (mitcad#563: it was read as a count of characters); the pages
        // follow it.
        let name_at = at + 0x40;
        let units: Vec<u16> = map
            .get(name_at..name_at + name_length)
            .ok_or_else(|| corrupt("a section name past the map's end"))?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .take_while(|&u| u != 0)
            .collect();
        let name = String::from_utf16_lossy(&units);
        let entries = name_at + name_length;
        if entries + 56 * count > map.len() {
            return Err(corrupt(format!("{name}: the page list past the map's end")));
        }
        let mut list = Vec::with_capacity(count);
        for k in 0..count {
            let e = entries + 56 * k;
            list.push((
                u64_at(&map, e)? as usize,
                u64_at(&map, e + 16)? as i64,
                u64_at(&map, e + 24)? as usize,
                u64_at(&map, e + 32)? as usize,
            ));
        }
        at = entries + 56 * count;
        s.listed.insert(name.clone(), size as u64);
        let wanted = [
            container::HEADER,
            container::CLASSES,
            container::HANDLES,
            container::OBJECTS,
        ];
        if !wanted.contains(&name.as_str()) {
            continue;
        }
        if encrypted == 1 {
            return Err(DwgError::Unsupported(format!(
                "the encrypted section {name}"
            )));
        }
        if size > limit {
            return Err(corrupt(format!("the section {name} claims {size} bytes")));
        }
        let mut data = vec![0u8; size];
        for (offset, id, uncompressed, compressed) in list {
            if uncompressed > limit {
                return Err(corrupt(format!(
                    "{name}: page {id} claims {uncompressed} bytes from a file of {}",
                    file.len()
                )));
            }
            let (page_at, _) = *pages
                .get(&id)
                .ok_or_else(|| corrupt(format!("{name}: page {id} is not in the page map")))?;
            let blocks = compressed
                .div_ceil(8)
                .checked_mul(8)
                .map(|aligned| aligned.div_ceil(251));
            let coded = blocks
                .and_then(|blocks| page_bytes(file, page_at, blocks.checked_mul(255)?))
                .ok_or_else(|| corrupt(format!("{name}: page {id} past the end")))?;
            let raw = rs_data(coded, coded.len() / 255, 251, encoding == 4)?;
            let raw = &raw[..compressed.min(raw.len())];
            // The page's data only: the section's bytes are zeros where
            // the data ends.
            let page = if compressed < uncompressed {
                decompress_bounded(raw, uncompressed)?
            } else {
                raw.to_vec()
            };
            if offset < size {
                let n = page.len().min(size - offset).min(max.max(uncompressed));
                data[offset..offset + n].copy_from_slice(&page[..n]);
            }
        }
        match name.as_str() {
            container::HEADER => s.header = data,
            container::CLASSES => s.classes = data,
            container::HANDLES => s.handles = data,
            _ => s.objects = data,
        }
    }
    if s.header.is_empty() || s.handles.is_empty() || s.objects.is_empty() {
        return Err(corrupt("no header, object map or objects section"));
    }
    Ok(s)
}

/// Writes an R2007 file (the test files): the meta data, the file header
/// (uncompressed), the page map, the data pages (compressed, coded and
/// interleaved) and the section map.
pub fn write(header: &HeaderVars, classes: &[Class], objects: &BTreeMap<u64, Vec<u8>>) -> Vec<u8> {
    write_edited(header, classes, objects, &|_, _| {})
}

/// [`write`], each page entry of the section map (offset, page size, id,
/// uncompressed and compressed size, two zeros) passed to `edit` with its
/// section's name before it is written: damaged files for the tests.
fn write_edited(
    header: &HeaderVars,
    classes: &[Class],
    objects: &BTreeMap<u64, Vec<u8>>,
    edit: &dyn Fn(&str, &mut [u64; 7]),
) -> Vec<u8> {
    use crate::objmap::object_stream;
    let v = crate::Version::R2007;
    let (object_data, map) = object_stream(objects, Vec::new(), 0);
    let sections: Vec<(&str, Vec<u8>, usize)> = vec![
        (container::HEADER, crate::header::write(v, header), 0x800),
        (
            container::CLASSES,
            crate::classes::write(classes, v),
            0xf800,
        ),
        (container::HANDLES, crate::objmap::write(&map), 0xf800),
        // Small pages, so that the objects take several.
        (container::OBJECTS, object_data, 0x400),
    ];
    // Data pages, ids from 2 (1 is the page map).
    let mut pages: Vec<(i64, Vec<u8>)> = Vec::new();
    let mut entries = Vec::new();
    for (name, data, page_size) in &sections {
        let mut list = Vec::new();
        for (k, chunk) in data.chunks(*page_size).enumerate() {
            let packed = compress(chunk);
            let (stored, compressed) = if packed.len() < chunk.len() {
                (packed, true)
            } else {
                (chunk.to_vec(), false)
            };
            let mut padded = stored.clone();
            padded.resize(stored.len().div_ceil(8) * 8, 0);
            let mut coded = rs_code(&padded, 251, true);
            coded.resize(coded.len().div_ceil(0x20) * 0x20, 0);
            let id = pages.len() as i64 + 2;
            list.push((
                k * page_size,
                coded.len(),
                id,
                chunk.len(),
                if compressed {
                    stored.len()
                } else {
                    chunk.len()
                },
            ));
            pages.push((id, coded));
        }
        entries.push((name.to_string(), data.len(), *page_size, list));
    }
    // The section map.
    let mut smap = Vec::new();
    for (name, size, max, list) in &entries {
        let units: Vec<u16> = name.encode_utf16().collect();
        for v in [
            *size as u64,
            *max as u64,
            0,
            0,
            // In bytes, with the terminating zero.
            2 * (units.len() as u64 + 1),
            0,
            4,
            list.len() as u64,
        ] {
            smap.extend_from_slice(&v.to_le_bytes());
        }
        for u in &units {
            smap.extend_from_slice(&u.to_le_bytes());
        }
        smap.extend_from_slice(&[0, 0]);
        for (offset, page_size, id, uncompressed, compressed) in list {
            let mut entry = [
                *offset as u64,
                *page_size as u64,
                *id as u64,
                *uncompressed as u64,
                *compressed as u64,
                0,
                0,
            ];
            edit(name.as_str(), &mut entry);
            for v in entry {
                smap.extend_from_slice(&v.to_le_bytes());
            }
        }
    }
    let system = |data: &[u8]| {
        let mut padded = data.to_vec();
        padded.resize(data.len().div_ceil(8) * 8, 0);
        let mut coded = rs_code(&padded, 239, true);
        coded.resize(coded.len().div_ceil(0x20) * 0x20, 0);
        coded
    };
    let section_map = system(&smap);
    let section_map_id = pages.len() as i64 + 2;
    // The page map: itself first, the data pages, the section map; its
    // own size depends on its length, which does not change with it.
    let page_map_data = |own: usize| {
        let mut m = Vec::new();
        m.extend_from_slice(&(own as u64).to_le_bytes());
        m.extend_from_slice(&1u64.to_le_bytes());
        for (id, coded) in &pages {
            m.extend_from_slice(&(coded.len() as u64).to_le_bytes());
            m.extend_from_slice(&(*id as u64).to_le_bytes());
        }
        m.extend_from_slice(&(section_map.len() as u64).to_le_bytes());
        m.extend_from_slice(&(section_map_id as u64).to_le_bytes());
        m
    };
    let first = system(&page_map_data(0));
    let page_map_raw = page_map_data(first.len());
    let page_map = system(&page_map_raw);
    // The file header data.
    let mut fh = vec![0u8; 0x110];
    let mut put = |at: usize, v: u64| fh[at..at + 8].copy_from_slice(&v.to_le_bytes());
    put(0, 0x70);
    put(0x18, 1);
    put(0x38, 0);
    put(0x40, 1);
    put(0x50, page_map_raw.len() as u64);
    put(0x58, page_map_raw.len() as u64);
    put(0xa0, entries.len() as u64 + 1);
    put(0xb0, smap.len() as u64);
    put(0xc0, section_map_id as u64);
    put(0xc8, smap.len() as u64);
    put(0xd8, 1);
    let mut header_page = vec![0u8; 0x20];
    header_page[0x18..0x1c].copy_from_slice(&(-(0x110i32)).to_le_bytes());
    header_page.extend(fh);
    let mut coded_header = rs_code(&header_page, 239, true);
    // Three code words of the 0x3d8 bytes, the rest zero (no check data).
    let blocks = header_page.len().div_ceil(239);
    if blocks < 3 {
        let mut padded = header_page.clone();
        padded.resize(3 * 239, 0);
        coded_header = rs_code(&padded, 239, true);
    }
    coded_header.resize(0x400, 0);

    let mut out = Vec::new();
    out.extend_from_slice(b"AC1021");
    out.extend_from_slice(&[0, 0, 0, 0, 0, crate::header::MAINTENANCE, 0]);
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&[0x1f, 0x00]);
    out.extend_from_slice(&30u16.to_le_bytes());
    out.extend_from_slice(&[0, 0, 0]);
    out.resize(0x80, 0);
    out.extend(coded_header);
    out.extend(page_map);
    for (_, coded) in pages {
        out.extend(coded);
    }
    out.extend(section_map);
    out
}

// --- R2007's own container -----------------------------------------------------

/// GF(256) of a primitive polynomial: its powers (twice over, so that the
/// sum of two logarithms indexes them) and their logarithms.
struct Field {
    exp: [u8; 512],
    log: [u8; 256],
}

impl Field {
    fn new(poly: u16) -> Field {
        let mut exp = [0u8; 512];
        let mut log = [0u8; 256];
        let mut x = 1u16;
        for (i, e) in exp.iter_mut().take(255).enumerate() {
            *e = x as u8;
            log[usize::from(x)] = i as u8;
            x <<= 1;
            if x & 0x100 != 0 {
                x ^= poly;
            }
        }
        exp.copy_within(0..255, 255);
        Field { exp, log }
    }

    fn mul(&self, a: u8, b: u8) -> u8 {
        if a == 0 || b == 0 {
            return 0;
        }
        let (la, lb) = (self.log[usize::from(a)], self.log[usize::from(b)]);
        self.exp[usize::from(la) + usize::from(lb)]
    }
}

/// A Reed-Solomon code (255, k) as R2007 files code their pages: a code
/// word's data bytes first and its 255 - k parity bytes after them, byte i
/// the coefficient of x^i of a polynomial that vanishes at α^1 to
/// α^(255 - k), α = x. Found on the format's own files
/// (`the_sample_files_codes_and_checksums`).
pub(crate) struct Code {
    field: Field,
    k: usize,
    /// The generator of the code words read from their last byte (its
    /// roots α^-1 to α^-(255 - k)), lowest degree first, its leading 1
    /// included.
    generator: Vec<u8>,
}

impl Code {
    /// The code of the file header and the system pages: (255, 239) over
    /// GF(256) of x^8 + x^6 + x^5 + x^3 + 1 (0x169).
    pub(crate) fn system() -> Code {
        Code::new(0x169, 239)
    }

    /// The code of the data pages: (255, 251) over GF(256) of x^8 + x^4 +
    /// x^3 + x^2 + 1 (0x11d).
    pub(crate) fn data() -> Code {
        Code::new(0x11d, 251)
    }

    fn new(poly: u16, k: usize) -> Code {
        let field = Field::new(poly);
        let mut generator = vec![1u8];
        for j in 1..=255 - k {
            let root = field.exp[255 - j];
            let mut next = vec![0u8; generator.len() + 1];
            for (d, &c) in generator.iter().enumerate() {
                next[d + 1] ^= c;
                next[d] ^= field.mul(c, root);
            }
            generator = next;
        }
        Code {
            field,
            k,
            generator,
        }
    }

    /// The parity bytes of a code word's `k` data bytes.
    fn parity(&self, data: &[u8]) -> Vec<u8> {
        let r = 255 - self.k;
        let mut reg = vec![0u8; r];
        for &m in data {
            let feedback = m ^ reg[r - 1];
            reg.copy_within(0..r - 1, 1);
            reg[0] = 0;
            for (x, &g) in reg.iter_mut().zip(&self.generator) {
                *x ^= self.field.mul(feedback, g);
            }
        }
        reg.reverse();
        reg
    }

    /// `data` coded in code words of k data bytes (the last padded with
    /// zeros), interleaved: byte j of word b at j * words + b.
    pub(crate) fn encode(&self, data: &[u8]) -> Vec<u8> {
        let blocks = data.len().div_ceil(self.k).max(1);
        let mut padded = data.to_vec();
        padded.resize(blocks * self.k, 0);
        let mut out = vec![0u8; blocks * 255];
        for (b, block) in padded.chunks(self.k).enumerate() {
            let parity = self.parity(block);
            for (j, &x) in block.iter().chain(&parity).enumerate() {
                out[j * blocks + b] = x;
            }
        }
        out
    }

    /// The code words of a plain section's page (encoding 1, not
    /// interleaved) of `len` bytes of data as stored, as the format's own
    /// R2007 files make them (mitcad#4877, found on every plain page the
    /// meta data names in `dwg/samples/a`): the data padded with zeros to
    /// a multiple of 8, the last word's rest filled with the file's
    /// padding bytes ([`Random::padding`]) from their first.
    fn plain_words(&self, data: &[u8], padding: &[u8]) -> Vec<u8> {
        let aligned = round_up(data.len(), 8);
        let blocks = aligned.div_ceil(self.k).max(1);
        let mut words = data.to_vec();
        words.resize(aligned, 0);
        let fill = blocks * self.k - aligned;
        let bytes = padding.iter().copied().cycle();
        words.extend(bytes.chain(std::iter::repeat(0)).take(fill));
        words
    }

    /// A plain section's page (encoding 1) of `data` as the format's own
    /// R2007 files have it (mitcad#4877): the data padded with zeros to a
    /// multiple of 8, then the parity bytes of each code word of k bytes
    /// ([`Code::plain_words`]: the last word filled with the padding
    /// bytes), then the padding bytes from their first (the last word's
    /// fill, and the page's rest), cut at `size` bytes, the page's size.
    /// Never shorter than the data and the parity bytes.
    pub(crate) fn plain_page(&self, data: &[u8], padding: &[u8], size: usize) -> Vec<u8> {
        let words = self.plain_words(data, padding);
        let aligned = round_up(data.len(), 8);
        let mut out = words[..aligned].to_vec();
        for word in words.chunks(self.k) {
            out.extend(self.parity(word));
        }
        let size = size.max(round_up(out.len(), 0x20));
        let room = size - out.len();
        out.extend(padding.iter().copied().cycle().take(room));
        out.resize(size, 0);
        out
    }

    /// Whether a plain section's page holds its code words as
    /// [`Code::plain_page`] lays them out: `page` its bytes (at least its
    /// data and parity bytes), `len` the size of its data as stored,
    /// `padding` the file's padding bytes (the last word's fill, which a
    /// short page does not hold whole).
    pub(crate) fn plain_page_holds(&self, page: &[u8], len: usize, padding: &[u8]) -> bool {
        let r = 255 - self.k;
        let aligned = round_up(len, 8);
        let blocks = aligned.div_ceil(self.k).max(1);
        if page.len() < aligned + r * blocks {
            return false;
        }
        let words = self.plain_words(&page[..aligned], padding);
        words
            .chunks(self.k)
            .enumerate()
            .all(|(b, word)| self.parity(word)[..] == page[aligned + r * b..aligned + r * (b + 1)])
    }
}

/// The order the checksums and CRCs of R2007 read their data in: each 8
/// bytes as bytes 6, 7, 4, 5, 2, 3, 0, 1 (16-bit units from the last); 4
/// bytes left as 2, 3, 0, 1; then the 2 and the 1 left as they are. Found
/// on the format's own files (`the_sample_files_codes_and_checksums`).
fn crc_order(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let (words, mut rest) = data.as_chunks::<8>();
    for w in words {
        out.extend_from_slice(&[w[6], w[7], w[4], w[5], w[2], w[3], w[0], w[1]]);
    }
    if rest.len() >= 4 {
        out.extend_from_slice(&[rest[2], rest[3], rest[0], rest[1]]);
        rest = &rest[4..];
    }
    out.extend_from_slice(rest);
    out
}

/// A table of a 64-bit CRC: of `poly` reflected (bits from the lowest) or
/// not (from the highest).
const fn crc64_table(poly: u64, reflected: bool) -> [u64; 256] {
    let mut table = [0u64; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = if reflected {
            i as u64
        } else {
            (i as u64) << 56
        };
        let mut k = 0;
        while k < 8 {
            let carry = if reflected { c & 1 } else { c >> 63 };
            c = if reflected { c >> 1 } else { c << 1 };
            if carry != 0 {
                c ^= poly;
            }
            k += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
}

/// The CRC of the pages and the maps: 0xAD93D23594C935A9 reflected.
static PAGE_CRC: [u64; 256] = crc64_table(0x95ac_9329_ac4b_c9b5, true);

/// The CRC of the file header: 0x42F0E1EBA9EA3693 (ECMA-182), not
/// reflected.
static HEADER_CRC: [u64; 256] = crc64_table(0x42f0_e1eb_a9ea_3693, false);

/// The seed of a checksum or CRC of `n` bytes: n * 0x343fd + 0x269ec3,
/// once more of that, the second in the high half over the first.
fn seed(n: usize) -> u64 {
    let first = (n as u64).wrapping_mul(0x343fd).wrapping_add(0x269ec3);
    let second = first.wrapping_mul(0x343fd).wrapping_add(0x269ec3);
    (second << 32) | first
}

/// The checksum of a data page (of its data uncompressed, in the section
/// map's entry after its sizes): the format's page checksum
/// ([`crate::crc::page_checksum`]) of the data in [`crc_order`], seeded
/// with the low half of [`seed`] of its size.
pub(crate) fn data_checksum(data: &[u8]) -> u32 {
    crate::crc::page_checksum(seed(data.len()) as u32, &crc_order(data))
}

/// The 64-bit CRC of a data page's bytes as stored (compressed when the
/// page is; the section map's entry's last field), and of the page map and
/// the section map, compressed and not (fields of the file header): the
/// register starts at the complement of [`seed`] of the size and reads the
/// bytes in [`crc_order`], not complemented at the end.
pub(crate) fn data_crc(data: &[u8]) -> u64 {
    crc_order(data).iter().fold(!seed(data.len()), |c, &b| {
        PAGE_CRC[((c ^ u64::from(b)) & 0xff) as usize] ^ (c >> 8)
    })
}

/// The ECMA-182 CRC of `data` (the specification's normal 64-bit CRC,
/// 5.12.1): the register starts at `register` (a seed of
/// [`update_seed1`] or [`update_seed2`], or a value of the check data),
/// reads the bytes in [`crc_order`] and is complemented at the end.
fn normal_crc(register: u64, data: &[u8]) -> u64 {
    !crc_order(data).iter().fold(register, |c, &b| {
        HEADER_CRC[(((c >> 56) ^ u64::from(b)) & 0xff) as usize] ^ (c << 8)
    })
}

/// The reflected CRC of `data` (the specification's mirrored 64-bit CRC,
/// 5.12.2) from `register`, not complemented at the end ([`data_crc`] is
/// it from [`update_seed1`] of the CRC seed 0).
fn mirrored_crc(register: u64, data: &[u8]) -> u64 {
    crc_order(data).iter().fold(register, |c, &b| {
        PAGE_CRC[((c ^ u64::from(b)) & 0xff) as usize] ^ (c >> 8)
    })
}

/// The register of a CRC of `n` bytes from the file's CRC seed `seed`,
/// the specification's first way (5.12): the pages', the maps' and the
/// checking sequence's. Of the seed 0 it is the complement of [`seed`].
fn update_seed1(seed: u64, n: usize) -> u64 {
    let s = seed
        .wrapping_add(n as u64)
        .wrapping_mul(0x343fd)
        .wrapping_add(0x269ec3);
    !(s | (s.wrapping_mul(0x343fd).wrapping_add(0x269ec3) << 32))
}

/// The register of a CRC of `n` bytes, the specification's second way
/// (5.12): the file header's data, uncompressed (0x108) and as stored
/// (0x10 before it). The format's own files have it for every size: the
/// registers found on them before (0x686a5c74bb328be4 of the 0x110 bytes
/// with the CRC not complemented at the end) are the same CRCs.
fn update_seed2(seed: u64, n: usize) -> u64 {
    let s = seed
        .wrapping_add(n as u64)
        .wrapping_mul(0x343fd)
        .wrapping_add(0x269ec3);
    !s.wrapping_mul((1 << 32) + 0x343fd)
        .wrapping_add(n as u64 + 0x269ec3)
}

/// The CRC of the file header's data (its last field, 0x108): of its 0x110
/// bytes with that field zero.
pub(crate) fn header_crc(data: &[u8]) -> u64 {
    let mut zeroed = data.to_vec();
    zeroed[0x108..0x110].fill(0);
    normal_crc(update_seed2(0, zeroed.len()), &zeroed)
}

/// The CRC of the file header's data as stored (compressed or not; 0x10
/// before it).
fn stored_header_crc(stored: &[u8]) -> u64 {
    normal_crc(update_seed2(0, stored.len()), stored)
}

/// The file header's data as stored: compressed when that is shorter
/// (5.2.1.3), with its CRC ([`stored_header_crc`]).
fn header_data(data: &[u8]) -> (Vec<u8>, u64) {
    let packed = compress(data);
    let stored = if packed.len() < data.len() {
        packed
    } else {
        data.to_vec()
    };
    let crc = stored_header_crc(&stored);
    (stored, crc)
}

/// The CRC random encoding of the file header (the specification's
/// 5.11): a table of 0x270 values made from the file's random seed (its
/// field 0x100), its first 0x80 values the padding bytes; each value
/// taken is two entries, the first the high half. The format's own files
/// take theirs in the specification's order (the section map's CRC seed,
/// the page map's, the check data's two random values and its encoded
/// CRC seed, the encoded CRC seed of 0xf8, the checking sequence's key),
/// from a place in the table that differs from file to file; this one
/// starts after the padding.
struct Random {
    table: [u32; 0x270],
    at: usize,
}

impl Random {
    fn new(seed: u64) -> Random {
        let mut table = [0u32; 0x270];
        table[0] = (seed as u32).wrapping_mul(0x343fd).wrapping_add(0x269ec3);
        table[1] = ((seed >> 32) as u32)
            .wrapping_mul(0x343fd)
            .wrapping_add(0x269ec3);
        let mut value = table[1];
        for (i, x) in table.iter_mut().enumerate().skip(2) {
            value = ((value >> 30) ^ value)
                .wrapping_mul(0x6c07_8965)
                .wrapping_add(i as u32);
            *x = value;
        }
        Random { table, at: 0x7f }
    }

    /// The next random value.
    fn next_value(&mut self) -> u64 {
        self.at += 2;
        if self.at + 1 >= self.table.len() {
            self.at = 1;
        }
        (u64::from(self.table[self.at]) << 32) | u64::from(self.table[self.at + 1])
    }

    /// `value`'s 10 bits spread over a random value: [`decode`] gives them
    /// back.
    fn encode(&mut self, value: u16) -> u64 {
        let random = self.next_value();
        let mut lo = (random as u32) & 0xdf7d_f7df;
        let mut hi = ((random >> 32) as u32) & 0xf7df_7df7;
        for (bit, lo_bit) in ENCODED_LO {
            if value & bit != 0 {
                lo |= lo_bit;
            }
        }
        for (bit, hi_bit) in ENCODED_HI {
            if value & bit != 0 {
                hi |= hi_bit;
            }
        }
        (u64::from(hi) << 32) | u64::from(lo)
    }

    /// `out` filled up to `len` bytes with the padding bytes, from the
    /// first (the format's own files fill the file header's page so, after
    /// its data's copies and after its code words).
    fn pad(&self, out: &mut Vec<u8>, len: usize) {
        let padding = self.table[..0x80].iter().flat_map(|x| x.to_le_bytes());
        let room = len.saturating_sub(out.len());
        out.extend(padding.cycle().take(room));
    }

    /// The padding bytes ([`Random::pad`]'s), once: the format's own files
    /// fill a plain page's last code word and the page's rest with them
    /// ([`Code::plain_page`]).
    fn padding(&self) -> Vec<u8> {
        self.table[..0x80]
            .iter()
            .flat_map(|x| x.to_le_bytes())
            .collect()
    }
}

/// The bits of an encoded value's low half (5.11).
const ENCODED_LO: [(u16, u32); 5] = [
    (0x200, 0x20),
    (0x100, 0x800),
    (0x80, 0x2_0000),
    (0x40, 0x80_0000),
    (0x20, 0x2000_0000),
];

/// The bits of an encoded value's high half (5.11).
const ENCODED_HI: [(u16, u32); 5] = [
    (0x10, 0x08),
    (0x8, 0x200),
    (0x4, 0x8000),
    (0x2, 0x20_0000),
    (0x1, 0x800_0000),
];

/// The 10 bits of a value of [`Random::encode`].
fn decode(value: u64) -> u16 {
    let (lo, hi) = (value as u32, (value >> 32) as u32);
    let mut out = 0;
    for (bit, lo_bit) in ENCODED_LO {
        if lo & lo_bit != 0 {
            out |= bit;
        }
    }
    for (bit, hi_bit) in ENCODED_HI {
        if hi & hi_bit != 0 {
            out |= bit;
        }
    }
    out
}

/// The check data's rotation (5.2.1.1.5): `value` rotated left by the
/// low five bits of `control`.
fn rotate(value: u64, control: u64) -> u64 {
    value.rotate_left((control & 0x1f) as u32)
}

fn bytes_of(values: &[u64]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// The check data's two CRCs (5.2.1.1.5) of its random values `r1` and
/// `r2`: the normal CRC of eight values made from them, and the mirrored
/// CRC of eight made from them and the first CRC.
fn check_crcs(r1: u64, r2: u64) -> (u64, u64) {
    let mut b = [0u64; 8];
    b[0] = rotate(r1, r2);
    b[1] = rotate(b[0], b[0]);
    b[2] = rotate(r2, b[1]);
    b[3] = rotate(b[2], b[2]);
    b[4] = rotate(r1, b[3]);
    b[5] = rotate(b[4], b[4]);
    b[6] = rotate(b[5], b[5]);
    b[7] = rotate(b[6], b[6]);
    let normal = normal_crc(!r2, &bytes_of(&b));
    let mut m = [0u64; 8];
    m[0] = rotate(r1, r2);
    m[1] = rotate(normal, m[0]);
    m[2] = rotate(r2, m[1]);
    m[3] = rotate(normal, m[2]);
    m[4] = rotate(r1, m[3]);
    m[5] = rotate(normal, m[4]);
    m[6] = rotate(r2, m[5]);
    m[7] = rotate(m[6], m[6]);
    (normal, mirrored_crc(!r1, &bytes_of(&m)))
}

/// The checking sequence's CRC (5.2.1.4, the 8 bytes before its key at the
/// file header page's start): the normal CRC of the key and the key
/// rotated by itself.
fn sequence_crc(key: u64) -> u64 {
    normal_crc(update_seed1(0, 16), &bytes_of(&[key, rotate(key, key)]))
}

/// The file header's seeds (5.2.1.1), its CRC seed 0 as the format's own
/// program writes it: the random seed (0x100), the section map's and the
/// page map's CRC seeds (0xe0, 0x20) and the encoded CRC seed (0xf8), each
/// the seed encoded; and the check data at the page's end (0x3d8: the
/// normal and the mirrored CRC, the two random values, the CRC seed
/// encoded), in the specification's order.
fn seed_header(fh: &mut [u8], random_seed: u64, random: &mut Random) -> [u64; 5] {
    let crc_seed = 0u16;
    let mut put = |at: usize, x: u64| fh[at..at + 8].copy_from_slice(&x.to_le_bytes());
    put(0x100, random_seed);
    put(0xf0, u64::from(crc_seed));
    put(0xe0, random.encode(crc_seed));
    put(0x20, random.encode(crc_seed));
    let (r1, r2) = (random.next_value(), random.next_value());
    let encoded = random.encode(crc_seed);
    let (normal, mirrored) = check_crcs(r1, r2);
    put(0xf8, random.encode(crc_seed));
    [normal, mirrored, r1, r2, encoded]
}

/// The hash code of a section's name in the section map, as the format's
/// own files have it (how it is made is not known here; these are the
/// sections written).
fn name_hash(name: &str) -> u64 {
    match name {
        "AcDb:FileDepList" => 0x6c42_05ca,
        "AcDb:AppInfo" => 0x3fa0_043e,
        "AcDb:Preview" => 0x40aa_0473,
        "AcDb:SummaryInfo" => 0x717a_060f,
        "AcDb:RevHistory" => 0x60a2_05b3,
        container::OBJECTS => 0x674c_05a9,
        "AcDb:ObjFreeSpace" => 0x77e2_061f,
        "AcDb:Template" => 0x4a14_04ce,
        container::HANDLES => 0x3f6e_0450,
        container::CLASSES => 0x3f54_045f,
        "AcDb:AuxHeader" => 0x54f0_050a,
        container::HEADER => 0x32b8_03d9,
        _ => 0,
    }
}

/// The largest page of a compressed section, as the format's own files
/// have them.
fn page_limit(name: &str) -> usize {
    match name {
        container::HEADER | "AcDb:AuxHeader" => 0x800,
        "AcDb:Template" => 0x400,
        "AcDb:RevHistory" => 0x1000,
        _ => 0xf800,
    }
}

fn round_up(n: usize, to: usize) -> usize {
    n.next_multiple_of(to)
}

/// The code words of a system page of `len` bytes uncompressed: room for
/// twice them, at least four, as the format's own files have it.
fn system_words(len: usize) -> usize {
    (2 * round_up(len, 8)).div_ceil(239).max(4)
}

/// The size of a system page of `len` bytes uncompressed.
fn system_page_size(len: usize) -> usize {
    round_up(system_words(len) * 255, 0x20)
}

/// A system page (the page map, the section map): its data compressed,
/// repeated as many times as its page holds and coded (255, 239),
/// interleaved. With the page, its data as stored (compressed) and the
/// repetitions.
fn coded_system_page(code: &Code, data: &[u8]) -> (Vec<u8>, Vec<u8>, usize) {
    let packed = compress(data);
    let stored = if packed.len() < data.len() {
        packed
    } else {
        data.to_vec()
    };
    let aligned = round_up(stored.len().max(1), 8);
    let words = system_words(data.len());
    let factor = (words * 239 / aligned).max(1);
    let mut unit = stored.clone();
    unit.resize(aligned, 0);
    let mut page = code.encode(&unit.repeat(factor));
    page.resize(round_up(page.len().max(words * 255), 0x20), 0);
    (page, stored, factor)
}

/// The file header's page (5.2.1) of its data `fh` (0x110 bytes, its seeds
/// set by [`seed_header`]): 0x20 bytes (the checking sequence's CRC and
/// key, the CRC of the data as stored at 0x10, its size at 0x18, negative
/// when it is not compressed), the data ([`header_data`]), together a
/// multiple of 8 bytes, repeated as many times as three code words (255,
/// 239) hold, the rest padding; coded, interleaved; padding up to the
/// check data (`check`) in the last 0x28 bytes of the 0x400. The data's own
/// CRC (its last field, [`header_crc`]) and the CRC of the data as stored
/// are written with `crcs`, zero without (files for a strict reader's
/// probe).
fn header_page(
    system: &Code,
    mut fh: Vec<u8>,
    check: [u64; 5],
    random: &mut Random,
    crcs: bool,
) -> Vec<u8> {
    let crc = if crcs { header_crc(&fh) } else { 0 };
    fh[0x108..0x110].copy_from_slice(&crc.to_le_bytes());
    let (data, crc) = header_data(&fh);
    let size = if data.len() < fh.len() {
        data.len() as i32
    } else {
        -(fh.len() as i32)
    };
    let key = random.next_value();
    let mut unit = bytes_of(&[sequence_crc(key), key, if crcs { crc } else { 0 }]);
    unit.extend_from_slice(&size.to_le_bytes());
    unit.extend_from_slice(&[0; 4]);
    unit.extend(data);
    unit.resize(round_up(unit.len(), 8), 0);
    let mut words = unit.repeat((3 * 239 / unit.len()).max(1));
    words.truncate(3 * 239);
    random.pad(&mut words, 3 * 239);
    let mut page = system.encode(&words);
    random.pad(&mut page, 0x3d8);
    page.extend(bytes_of(&check));
    debug_assert_eq!(page.len(), 0x400);
    page
}

/// R2007's own file (the specification's chapter 5), of the data sections
/// of [`crate::write::data_sections`]: the meta data, the file header
/// (compressed, repeated as many times as its three code words hold), the
/// page map and its copy, the data pages (compressed sections compressed
/// and coded (255, 251), interleaved; the others coded and not
/// interleaved, their parity bytes after their data and the padding bytes
/// after those, [`Code::plain_page`]), the section
/// map and its copy, and the file header's copy at the end. Pages are
/// numbered from 3, as in the format's own files. Each page's checksum
/// ([`data_checksum`]) and CRC ([`data_crc`]), the maps' CRCs and the file
/// header's ([`header_crc`], and of its data compressed, [`header_data`])
/// are those the format's own files have; the file header's seeds, its
/// checking sequence, its padding and its check data are made from the
/// CRC random encoding ([`Random`], [`seed_header`], [`header_page`]) of
/// the drawing's `seed`, as the specification makes them (5.2.1); the
/// system pages' room after their code words is zero. The file is checked
/// as written ([`check`]).
pub(crate) fn assemble(
    header: Vec<u8>,
    classes: &[Class],
    objects: &BTreeMap<u64, Vec<u8>>,
    date: (i32, i32),
    metric: bool,
    seed: u64,
) -> Vec<u8> {
    let v = crate::Version::R2007;
    let content = crate::write::Content {
        classes,
        objects,
        // R2007 has no data storage: its bodies are in their entities.
        bodies: &[],
    };
    let sections = crate::write::data_sections(v, header, &content, date, metric, seed);
    let (system, data_code) = (Code::system(), Code::data());
    // The padding bytes of the file's random encoding: the fill of a plain
    // page's last code word.
    let padding = Random::new(seed).padding();
    // The data pages, numbered from 3; each section's page entries
    // (offset, page size, number, size, compressed size, checksum, CRC).
    let mut pages: Vec<Vec<u8>> = Vec::new();
    let mut first_page: BTreeMap<&str, usize> = BTreeMap::new();
    let mut listed = Vec::new();
    for s in &sections {
        let max = if s.compressed {
            page_limit(s.name)
        } else {
            s.page
        };
        let mut entries = Vec::new();
        for (k, chunk) in s.data.chunks(max).enumerate() {
            // The page, the size of its data as stored and their CRC (of
            // the compressed bytes, or of the data as it is).
            let (bytes, stored, crc) = if s.compressed {
                let packed = compress(chunk);
                let mut stored = if packed.len() < chunk.len() {
                    packed
                } else {
                    chunk.to_vec()
                };
                let len = stored.len();
                let crc = data_crc(&stored);
                stored.resize(round_up(len, 8), 0);
                let mut bytes = data_code.encode(&stored);
                bytes.resize(round_up(bytes.len(), 0x20), 0);
                (bytes, len, crc)
            } else {
                // Coded, not interleaved, the page sized as if its whole
                // room were coded ([`Code::plain_page`]).
                let size = round_up((max * 255).div_ceil(251), 0x20);
                let bytes = data_code.plain_page(chunk, &padding, size);
                (bytes, chunk.len(), data_crc(chunk))
            };
            first_page.entry(s.name).or_insert(pages.len());
            entries.push([
                (k * max) as u64,
                max as u64,
                pages.len() as u64 + 3,
                chunk.len() as u64,
                stored as u64,
                u64::from(data_checksum(chunk)),
                crc,
            ]);
            pages.push(bytes);
        }
        listed.push((s, max, entries));
    }
    let count = pages.len() as u64;
    let (section_map_id, page_map_id) = (count + 3, count + 7);
    // The section map: the plain sections from the last page's back, the
    // compressed ones, an unnamed empty one.
    let mut smap = Vec::new();
    let put = |smap: &mut Vec<u8>, x: u64| smap.extend_from_slice(&x.to_le_bytes());
    let plain = listed.iter().filter(|l| !l.0.compressed).rev();
    for (s, max, entries) in plain.chain(listed.iter().filter(|l| l.0.compressed)) {
        let units: Vec<u16> = s.name.encode_utf16().chain([0]).collect();
        let encoding = if s.compressed { 4 } else { 1 };
        for x in [
            s.data.len() as u64,
            *max as u64,
            u64::from(s.encrypted),
            name_hash(s.name),
            2 * units.len() as u64,
            0,
            encoding,
            entries.len() as u64,
        ] {
            put(&mut smap, x);
        }
        for u in units {
            smap.extend_from_slice(&u.to_le_bytes());
        }
        for entry in entries {
            for x in entry {
                put(&mut smap, *x);
            }
        }
    }
    for x in [0, 0xf800, 0, 0, 0, 0, 4, 0] {
        put(&mut smap, x);
    }
    let (section_map, smap_stored, smap_factor) = coded_system_page(&system, &smap);
    // The page map: itself and its copy, the data pages, the section map
    // and its copy, each with its size; its size depends on its length
    // only.
    let page_map_len = 16 * (pages.len() + 4);
    let page_map_size = system_page_size(page_map_len);
    let mut in_order = vec![
        (page_map_size, page_map_id),
        (page_map_size, page_map_id + 1),
    ];
    in_order.extend(pages.iter().zip(3..).map(|(p, id)| (p.len(), id)));
    in_order.push((section_map.len(), section_map_id));
    in_order.push((section_map.len(), section_map_id + 1));
    let mut pmap = Vec::new();
    for (size, id) in in_order {
        put(&mut pmap, size as u64);
        put(&mut pmap, id);
    }
    debug_assert_eq!(pmap.len(), page_map_len);
    let (page_map, pmap_stored, pmap_factor) = coded_system_page(&system, &pmap);
    debug_assert_eq!(page_map.len(), page_map_size);
    // Where the pages start, from 0x480.
    let mut offsets = Vec::new();
    let mut at = 2 * page_map.len();
    for p in &pages {
        offsets.push(at);
        at += p.len();
    }
    let end = at + 2 * section_map.len();
    // The file header's data.
    let mut fh = vec![0u8; 0x110];
    for (at, x) in [
        (0x00, 0x70),
        (0x08, 0x480 + end + 0x400),
        (0x18, pmap_factor),
        (0x28, page_map.len()),
        (0x30, page_map_id as usize + 1),
        (0x40, page_map_id as usize),
        (0x48, end),
        (0x50, pmap_stored.len()),
        (0x58, pmap.len()),
        (0x60, pages.len() + 4),
        (0x68, page_map_id as usize + 1),
        (0x70, 0x20),
        (0x78, 0x40),
        (0x88, 0xf800),
        (0x90, 4),
        (0x98, 1),
        (0xa0, sections.len() + 1),
        (0xb0, smap_stored.len()),
        (0xb8, section_map_id as usize + 1),
        (0xc0, section_map_id as usize),
        (0xc8, smap.len()),
        (0xd8, smap_factor),
        (0xe8, 0x60100),
    ] {
        fh[at..at + 8].copy_from_slice(&(x as u64).to_le_bytes());
    }
    // The maps' CRCs, compressed and not; the file header's own last.
    for (at, crc) in [
        (0x10, data_crc(&pmap_stored)),
        (0x80, data_crc(&pmap)),
        (0xa8, data_crc(&smap)),
        (0xd0, data_crc(&smap_stored)),
    ] {
        fh[at..at + 8].copy_from_slice(&crc.to_le_bytes());
    }
    let mut random = Random::new(seed);
    let check_data = seed_header(&mut fh, seed, &mut random);
    let header_page = header_page(&system, fh, check_data, &mut random, true);
    // The meta data: as R2004's, the addresses those of the pages.
    let address = |name: &str| {
        first_page
            .get(name)
            .map_or(0, |k| 0x480 + offsets[*k] as u32)
    };
    let maintenance = crate::header::maintenance_of(v);
    let number = crate::write::version_number(v);
    let mut out = Vec::with_capacity(0x480 + end + 0x400);
    out.extend_from_slice(v.id().as_bytes());
    out.extend_from_slice(&[0, 0, 0, 0, 0, maintenance, 3]);
    out.extend_from_slice(&address("AcDb:Preview").to_le_bytes());
    out.extend_from_slice(&[number, maintenance]);
    out.extend_from_slice(&30u16.to_le_bytes()); // ANSI 1252
    out.extend_from_slice(&[0, number, maintenance]);
    for x in [
        0, // not encrypted
        0,
        address("AcDb:SummaryInfo"),
        0, // no VBA project
        0x80,
        address("AcDb:AppInfo"),
    ] {
        out.extend_from_slice(&x.to_le_bytes());
    }
    out.resize(0x80, 0);
    out.extend_from_slice(&header_page);
    out.extend_from_slice(&page_map);
    out.extend_from_slice(&page_map);
    for p in pages {
        out.extend(p);
    }
    out.extend_from_slice(&section_map);
    out.extend_from_slice(&section_map);
    out.extend(header_page);
    debug_assert_eq!(out.len(), 0x480 + end + 0x400);
    debug_assert_eq!(check(&out), Ok(()));
    out
}

/// Checks an R2007 file as a strict reader may: the file header's CRC and
/// that of its data as stored, its checking sequence's CRC, its check
/// data's CRCs and its encoded CRC seeds, the maps' CRCs, each data page's
/// checksum and CRC, a plain page's code words ([`Code::plain_page_holds`],
/// their last word's fill the padding bytes of the file's random seed),
/// and the sections as [`read`] reads them. The writer
/// checks its own files so ([`assemble`]); the tests check the format's own
/// files so too (`the_sample_files_codes_and_checksums`).
pub(crate) fn check(file: &[u8]) -> Result<(), DwgError> {
    let coded = file
        .get(0x80..0x80 + 3 * 255)
        .ok_or_else(|| corrupt("no file header"))?;
    let words = rs_data(coded, 3, 239, true)?;
    let header = file_header(file)?;
    if header.len() < 0x110 {
        return Err(corrupt("the file header's data is short"));
    }
    let g = |at: usize| u64_at(&header, at).unwrap_or(0);
    let n = |at: usize| g(at) as usize;
    if header_crc(&header) != g(0x108) {
        return Err(corrupt("the file header's CRC"));
    }
    let size = i32::from_le_bytes([words[0x18], words[0x19], words[0x1a], words[0x1b]]);
    let len = size.unsigned_abs() as usize;
    let data = words
        .get(0x20..0x20 + len)
        .ok_or_else(|| corrupt("the file header's data past its page"))?;
    if stored_header_crc(data) != u64_at(&words, 0x10)? {
        return Err(corrupt("the CRC of the file header's data"));
    }
    if sequence_crc(u64_at(&words, 0x08)?) != u64_at(&words, 0)? {
        return Err(corrupt("the file header's checking sequence"));
    }
    // The check data at the page's end, and the CRC seed encoded as the
    // seed is.
    let page = file
        .get(0x80..0x480)
        .ok_or_else(|| corrupt("the file header's page ends early"))?;
    let at = |k: usize| u64_at(page, 0x3d8 + 8 * k);
    if check_crcs(at(2)?, at(3)?) != (at(0)?, at(1)?) {
        return Err(corrupt("the file header's check data"));
    }
    let crc_seed = g(0xf0) & 0x3ff;
    for encoded in [g(0x20), g(0xe0), g(0xf8), at(4)?] {
        if u64::from(decode(encoded)) != crc_seed {
            return Err(corrupt("the file header's CRC seeds"));
        }
    }
    // A system page's bytes as stored: its first copy.
    let stored = |at: usize, compressed: usize, factor: usize| {
        let blocks = (round_up(compressed, 8) * factor.max(1)).div_ceil(239);
        let coded = page_bytes(file, at, blocks * 255)
            .ok_or_else(|| corrupt("a system page past the end"))?;
        let data = rs_data(coded, blocks, 239, true)?;
        Ok::<_, DwgError>(data[..compressed.min(data.len())].to_vec())
    };
    let page_map = system_page(file, n(0x38), n(0x50), n(0x58), n(0x18))?;
    let page_map_stored = stored(n(0x38), n(0x50), n(0x18))?;
    if data_crc(&page_map_stored) != g(0x10) || data_crc(&page_map) != g(0x80) {
        return Err(corrupt("the page map's CRCs"));
    }
    let mut pages: BTreeMap<i64, usize> = BTreeMap::new();
    let mut offset = 0usize;
    for pair in page_map.as_chunks::<16>().0 {
        pages.insert((u64_at(pair, 8)? as i64).abs(), offset);
        offset = offset.saturating_add(u64_at(pair, 0)? as usize);
    }
    let map_at = *pages
        .get(&(g(0xc0) as i64))
        .ok_or_else(|| corrupt("the page map has no section map page"))?;
    let map = system_page(file, map_at, n(0xb0), n(0xc8), n(0xd8))?;
    let map_stored = stored(map_at, n(0xb0), n(0xd8))?;
    if data_crc(&map_stored) != g(0xd0) || data_crc(&map) != g(0xa8) {
        return Err(corrupt("the section map's CRCs"));
    }
    let data_code = Code::data();
    let padding = Random::new(g(0x100)).padding();
    let mut at = 0;
    while at + 0x40 <= map.len() {
        let name_length = u64_at(&map, at + 0x20)? as usize;
        let interleaved = u64_at(&map, at + 0x30)? == 4;
        let count = u64_at(&map, at + 0x38)? as usize;
        at += 0x40 + name_length;
        for _ in 0..count {
            let mut entry = [0u64; 7];
            for (k, x) in entry.iter_mut().enumerate() {
                *x = u64_at(&map, at + 8 * k)?;
            }
            at += 56;
            let [_, _, id, size, compressed, checksum, crc] = entry;
            let (size, compressed) = (size as usize, compressed as usize);
            let page_at = *pages
                .get(&(id as i64))
                .ok_or_else(|| corrupt(format!("page {id} is not in the page map")))?;
            let blocks = round_up(compressed, 8).div_ceil(251);
            let coded = page_bytes(file, page_at, blocks * 255)
                .ok_or_else(|| corrupt(format!("page {id} past the end")))?;
            // A plain page's code words: their parity bytes after its data,
            // its last word filled with the padding bytes.
            if !interleaved
                && compressed > 0
                && !data_code.plain_page_holds(coded, compressed, &padding)
            {
                return Err(corrupt(format!("page {id}'s code words")));
            }
            let raw = rs_data(coded, blocks, 251, interleaved)?;
            let raw = raw
                .get(..compressed)
                .ok_or_else(|| corrupt(format!("page {id} past its code words")))?;
            let data = if compressed < size {
                decompress(raw, size)?
            } else {
                raw[..size.min(raw.len())].to_vec()
            };
            if u64::from(data_checksum(&data)) != checksum {
                return Err(corrupt(format!("page {id}'s checksum")));
            }
            if data_crc(raw) != crc {
                return Err(corrupt(format!("page {id}'s CRC")));
            }
        }
    }
    read(file).map(|_| ())
}

/// Files for a strict reader's probe (the tests): an R2007 file of
/// [`assemble`] with some of its CRCs zero, each named: `no-header-crcs`
/// (the file header's and that of its data as stored), `no-map-crcs` (the
/// page map's and the section map's, the file header's CRCs made again),
/// `no-check-data` (the file header page's check data zero, as the writer
/// left it before mitcad#4877).
#[cfg(test)]
pub(crate) fn probe_variants(file: &[u8]) -> Vec<(&'static str, Vec<u8>)> {
    let system = Code::system();
    let fh = file_header(file).unwrap();
    let with = |page: Vec<u8>| {
        let mut out = file.to_vec();
        let end = out.len() - 0x400;
        out[0x80..0x480].copy_from_slice(&page);
        out[end..].copy_from_slice(&page);
        out
    };
    let page = |mut fh: Vec<u8>, crcs: bool| {
        let seed = u64_at(&fh, 0x100).unwrap();
        let mut random = Random::new(seed);
        let check = seed_header(&mut fh, seed, &mut random);
        header_page(&system, fh, check, &mut random, crcs)
    };
    let mut no_maps = fh.clone();
    for at in [0x10, 0x80, 0xa8, 0xd0] {
        no_maps[at..at + 8].fill(0);
    }
    let mut no_check = page(fh.clone(), true);
    no_check[0x3d8..].fill(0);
    vec![
        ("no-header-crcs", with(page(fh, false))),
        ("no-map-crcs", with(page(no_maps, true))),
        ("no-check-data", with(no_check)),
    ]
}

/// What [`walk`] finds in an R2007 file.
#[cfg(test)]
pub(crate) struct Walked {
    /// The file header's data.
    pub(crate) header: Vec<u8>,
    /// The page map: each page's number, its offset from 0x480 and size.
    pub(crate) pages: Vec<(i64, usize, usize)>,
    /// The section map: each section's head (size, page size, encrypted,
    /// hash code, name length, 0, encoding, page count), name and pages
    /// (offset, page size, number, size, compressed size, checksum, CRC).
    pub(crate) sections: Vec<([u64; 8], String, Vec<[u64; 7]>)>,
    /// Each data page's checksum, and its data's by [`data_checksum`].
    pub(crate) checksums: Vec<(u32, u32)>,
}

/// Walks an R2007 file (the tests): its file header's code words, the page
/// map's, the section map's and every page's of a compressed section are
/// those [`Code`] makes of their data; each page's data is read.
#[cfg(test)]
pub(crate) fn walk(file: &[u8]) -> Walked {
    let (system, data_code) = (Code::system(), Code::data());
    let coded = &file[0x80..0x80 + 3 * 255];
    let words = rs_data(coded, 3, 239, true).unwrap();
    assert_eq!(system.encode(&words), coded, "the file header");
    let header = file_header(file).unwrap();
    let g = |at: usize| u64_at(&header, at).unwrap() as usize;
    let recode = |at: usize, compressed: usize, factor: usize, what: &str| {
        let blocks = (round_up(compressed, 8) * factor).div_ceil(239);
        let coded = page_bytes(file, at, blocks * 255).unwrap();
        let words = rs_data(coded, blocks, 239, true).unwrap();
        assert_eq!(system.encode(&words), coded, "{what}");
    };
    recode(g(0x38), g(0x50), g(0x18), "the page map");
    let page_map = system_page(file, g(0x38), g(0x50), g(0x58), g(0x18)).unwrap();
    let mut pages = Vec::new();
    let mut offset = 0;
    for pair in page_map.as_chunks::<16>().0 {
        let size = u64_at(pair, 0).unwrap() as usize;
        pages.push((u64_at(pair, 8).unwrap() as i64, offset, size));
        offset += size;
    }
    let at_of = |id: i64| pages.iter().find(|p| p.0 == id).unwrap().1;
    let map_at = at_of(g(0xc0) as i64);
    recode(map_at, g(0xb0), g(0xd8), "the section map");
    let map = system_page(file, map_at, g(0xb0), g(0xc8), g(0xd8)).unwrap();
    let mut sections = Vec::new();
    let mut checksums = Vec::new();
    let mut at = 0;
    while at + 0x40 <= map.len() {
        let mut head = [0u64; 8];
        for (k, x) in head.iter_mut().enumerate() {
            *x = u64_at(&map, at + 8 * k).unwrap();
        }
        let name_at = at + 0x40;
        at = name_at + head[4] as usize;
        let units: Vec<u16> = map[name_at..at]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .take_while(|&u| u != 0)
            .collect();
        let name = String::from_utf16_lossy(&units);
        let mut list = Vec::new();
        for _ in 0..head[7] {
            let mut entry = [0u64; 7];
            for (k, x) in entry.iter_mut().enumerate() {
                *x = u64_at(&map, at + 8 * k).unwrap();
            }
            at += 56;
            let [_, _, id, size, compressed, checksum, _] = entry.map(|x| x as usize);
            let blocks = round_up(compressed, 8).div_ceil(251);
            let coded = page_bytes(file, at_of(id as i64), blocks * 255).unwrap();
            let raw = rs_data(coded, blocks, 251, head[6] == 4).unwrap();
            if head[6] == 4 {
                assert_eq!(data_code.encode(&raw), coded, "{name}: page {id}");
            }
            let raw = &raw[..compressed];
            let data = if compressed < size {
                decompress(raw, size).unwrap()
            } else {
                raw[..size].to_vec()
            };
            checksums.push((checksum as u32, data_checksum(&data)));
            list.push(entry);
        }
        sections.push((head, name, list));
    }
    Walked {
        header,
        pages,
        sections,
        checksums,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plain section's page (mitcad#4877) as the format's own files lay
    /// it out: the data first, then each code word's parity bytes, then
    /// the padding bytes from their first; the last word is the data's rest
    /// and the padding bytes after the parity, also in a page too short to
    /// hold that word whole; the reader reads the data back, and a parity
    /// byte changed no longer holds. (`the_sample_files_codes_and_checksums`
    /// checks the layout on the format's own files through [`check`].)
    #[test]
    fn plain_pages_carry_their_parity_after_their_data() {
        let code = Code::data();
        let padding = Random::new(0x1234_5678_9abc_def0).padding();
        assert_eq!(padding.len(), 0x200);
        // Three words: 600 bytes in a page of 0x300 bytes' room.
        let data: Vec<u8> = (0..600).map(|i| (i * 7 + 3) as u8).collect();
        let size = round_up((0x300 * 255usize).div_ceil(251), 0x20);
        let page = code.plain_page(&data, &padding, size);
        assert_eq!(page.len(), size);
        assert_eq!(&page[..600], &data[..]);
        for (b, word) in data.chunks(251).take(2).enumerate() {
            assert_eq!(&page[600 + 4 * b..604 + 4 * b], &code.parity(word)[..]);
        }
        let mut last = data[502..].to_vec();
        last.extend_from_slice(&padding[..3 * 251 - 600]);
        assert_eq!(&page[608..612], &code.parity(&last)[..]);
        assert_eq!(&page[612..size], &padding[..size - 612]);
        assert!(code.plain_page_holds(&page, 600, &padding));
        let raw = rs_data(&page, 3, 251, false).unwrap();
        assert_eq!(&raw[..600], &data[..]);
        let mut broken = page.clone();
        broken[601] ^= 1;
        assert!(!code.plain_page_holds(&broken, 600, &padding));
        // One word of 88 bytes in a page of 0xa0: the page ends in the
        // middle of the word's fill.
        let short: Vec<u8> = (0..88).map(|i| i as u8).collect();
        let size = round_up((0x80 * 255usize).div_ceil(251), 0x20);
        assert_eq!(size, 0xa0);
        let page = code.plain_page(&short, &padding, size);
        assert_eq!(page.len(), 0xa0);
        let mut word = short.clone();
        word.extend_from_slice(&padding[..251 - 88]);
        assert_eq!(&page[88..92], &code.parity(&word)[..]);
        assert_eq!(&page[92..], &padding[..0xa0 - 92]);
        assert!(code.plain_page_holds(&page, 88, &padding));
        // Data not a multiple of 8: padded with zeros before the parity.
        let odd: Vec<u8> = vec![9; 13];
        let page = code.plain_page(&odd, &padding, 0xa0);
        assert_eq!(&page[13..16], &[0, 0, 0]);
        assert!(code.plain_page_holds(&page, 13, &padding));
    }

    /// Every code word [`Code`] makes vanishes at α^1 to α^(255 - k), byte
    /// i the coefficient of x^i; the parity bytes of the data 1, 0, 0, …
    /// (`the_sample_files_codes_and_checksums` checks the codes against the
    /// format's own files).
    #[test]
    fn code_words_vanish_at_their_roots() {
        let system: &[u8] = &[
            0x6a, 0xe3, 0x63, 0x1f, 0xa1, 0x24, 0x9e, 0x44, 0x13, 0x1e, 0x2f, 0xfc, 0xfd, 0xce,
            0xa9, 0xdb,
        ];
        let data: &[u8] = &[0x74, 0xe7, 0xd8, 0x1e];
        for (code, parity) in [(Code::system(), system), (Code::data(), data)] {
            let mut one = vec![0u8; code.k];
            one[0] = 1;
            assert_eq!(code.parity(&one), parity);
            let bytes: Vec<u8> = (0..3 * code.k).map(|i| (i * 37 + 11) as u8).collect();
            let coded = code.encode(&bytes);
            assert_eq!(rs_data(&coded, 3, code.k, true).unwrap(), bytes);
            for b in 0..3 {
                let word: Vec<u8> = (0..255).map(|j| coded[j * 3 + b]).collect();
                for j in 1..=255 - code.k {
                    // The word at α^j, from its last byte.
                    let alpha = code.field.exp[j];
                    let value = word
                        .iter()
                        .rev()
                        .fold(0, |acc, &c| code.field.mul(acc, alpha) ^ c);
                    assert_eq!(value, 0, "word {b} at α^{j}");
                }
            }
        }
    }

    /// Pages' checksums and CRCs of drawings of the format's own program:
    /// its template record (an empty description, MEASUREMENT 0, stored as
    /// it is) with the checksum 0x487336b2 and the CRC 0xeeab8decfb074960,
    /// with MEASUREMENT 1 the CRC 0x6742121188ba9609, its revision history
    /// (one revision) with the checksum 0xea4fde94.
    #[test]
    fn pages_checksums_and_crcs_are_the_files() {
        assert_eq!(data_checksum(&[1, 0, 0, 0, 0, 0]), 0x4873_36b2);
        assert_eq!(data_crc(&[1, 0, 0, 0, 0, 0]), 0xeeab_8dec_fb07_4960);
        assert_eq!(data_crc(&[1, 0, 0, 0, 1, 0]), 0x6742_1211_88ba_9609);
        let mut history = [0u8; 16];
        history[8] = 1;
        assert_eq!(data_checksum(&history), 0xea4f_de94);
        // The order the data is read in: 16-bit units from the last of
        // each 8 bytes, then of 4, then the rest as it is.
        let data: Vec<u8> = (0..15).collect();
        assert_eq!(
            crc_order(&data),
            [6, 7, 4, 5, 2, 3, 0, 1, 10, 11, 8, 9, 12, 13, 14]
        );
    }

    /// The registers found on the format's own files for the file header's
    /// CRCs (of the 0x110 bytes, and of the data as stored for the sizes
    /// its files have), with the CRC not complemented at the end, give the
    /// CRCs of the specification's [`update_seed2`]: so the CRC of the data
    /// as stored is known for every size.
    #[test]
    fn the_registers_found_are_the_second_seed() {
        let found = [
            (0x110, 0x686a_5c74_bb32_8be4u64),
            (0xa3, 0xda08_8710_f3ea_d1f8),
            (0xa4, 0xf9af_353b_747e_4113),
            (0xa5, 0x407f_f117_58d6_0560),
            (0xa6, 0x7562_1e99_3b47_b3c2),
            (0xa8, 0x6874_de3b_0c7d_5e83),
            (0xab, 0xad27_010c_e72a_f313),
        ];
        for (len, register) in found {
            let data: Vec<u8> = (0..len).map(|k| (k * 7 + 3) as u8).collect();
            assert_eq!(
                !normal_crc(register, &data),
                normal_crc(update_seed2(0, len), &data),
                "{len:#x}"
            );
        }
        // The first seed of 0 is the complement of the pages' seed.
        for n in [0, 6, 16, 0x110, 0xf800] {
            assert_eq!(update_seed1(0, n), !seed(n), "{n}");
        }
        // The file header's data as stored, read back whole.
        let mut data = vec![0u8; 0x110];
        for (k, x) in data.iter_mut().enumerate() {
            if k % 24 < 8 {
                *x = (k * 7) as u8;
            }
        }
        let (packed, crc) = header_data(&data);
        assert!(packed.len() < data.len());
        assert_eq!(crc, stored_header_crc(&packed));
        assert_eq!(decompress(&packed, 0x110).unwrap(), data);
    }

    /// The file header's check data, checking sequence and seeds as a
    /// drawing of the format's own program has them (an R2007 sample of
    /// `mitcad_testfiles/dwg/samples/a`): its random seed's table gives
    /// the check data's random values, each two entries, the high half
    /// first; the CRCs of the check data and of the checking sequence are
    /// the specification's; its encoded seeds decode to its CRC seed 0.
    #[test]
    fn the_check_data_of_a_file_of_the_format() {
        let random = Random::new(0xbb14_d5eb_1b11_166e);
        let pair = |k: usize| (u64::from(random.table[k]) << 32) | u64::from(random.table[k + 1]);
        let (r1, r2) = (0x7e76_9a9a_fbc4_f305, 0xe7ec_183d_aad0_bf56);
        assert_eq!(pair(221), r1);
        assert_eq!(pair(223), r2);
        assert_eq!(
            check_crcs(r1, r2),
            (0x563a_6d62_341c_980b, 0xc150_f47f_424d_514e)
        );
        // The checking sequence's key, then its CRC.
        assert_eq!(pair(229), 0x1c0e_3f91_9a9a_ae1b);
        assert_eq!(sequence_crc(0x1c0e_3f91_9a9a_ae1b), 0x6618_2e19_41fb_951b);
        // The section map's and the page map's CRC seeds, the check data's
        // and 0xf8's encoded CRC seed: 0, each a random value masked.
        for (encoded, k) in [
            (0xe01a_60a3_8841_01da, 217),
            (0x2090_25b3_8435_f55b, 219),
            (0xc60b_7105_c129_c640, 225),
            (0x1495_3c52_8f04_a71e, 227),
        ] {
            assert_eq!(decode(encoded), 0);
            assert_eq!(encoded, pair(k) & 0xf7df_7df7_df7d_f7df, "{k}");
        }
        // Encoded and decoded, every 10-bit value.
        let mut random = Random::new(7);
        for value in 0..0x400u16 {
            assert_eq!(decode(random.encode(value)), value);
        }
    }

    /// A written file header carries what [`check`] checks: the seeds and
    /// check data of its random seed, its checking sequence, its CRCs; its
    /// padding is the table's first bytes.
    #[test]
    fn a_written_file_header_is_seeded() {
        let mut fh = vec![0u8; 0x110];
        fh[..8].copy_from_slice(&0x70u64.to_le_bytes());
        let seed = 0x1234_5678_9abc_def0;
        let mut random = Random::new(seed);
        let check = seed_header(&mut fh, seed, &mut random);
        let page = header_page(&Code::system(), fh.clone(), check, &mut random, true);
        assert_eq!(page.len(), 0x400);
        assert_eq!(u64_at(&fh, 0x100).unwrap(), seed);
        for at in [0x20, 0xe0, 0xf8] {
            assert_eq!(decode(u64_at(&fh, at).unwrap()), 0, "{at:#x}");
        }
        let words = rs_data(&page, 3, 239, true).unwrap();
        assert_eq!(
            sequence_crc(u64_at(&words, 8).unwrap()),
            u64_at(&words, 0).unwrap()
        );
        let at = |k: usize| u64_at(&page, 0x3d8 + 8 * k).unwrap();
        assert_eq!(check_crcs(at(2), at(3)), (at(0), at(1)));
        let first = random.table[0].to_le_bytes();
        assert_eq!(page[3 * 255..3 * 255 + 4], first);
    }

    /// The format's own R2007 drawings (`mitcad_testfiles/dwg/samples/a` in
    /// `MITCAD_DWG_SAMPLES`): their file header, system pages and the pages
    /// of compressed sections coded as [`Code`] codes them, every data
    /// page's checksum that of [`data_checksum`], and every CRC as
    /// [`check`] checks it. Skipped when the variable is unset.
    #[test]
    fn the_sample_files_codes_and_checksums() {
        let Some(root) = std::env::var_os("MITCAD_DWG_SAMPLES") else {
            eprintln!("MITCAD_DWG_SAMPLES is not set: the sample drawings are skipped");
            return;
        };
        let dir = std::path::PathBuf::from(root).join("a");
        let mut files = 0;
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let file = std::fs::read(&path).unwrap();
            if !file.starts_with(b"AC1021") {
                continue;
            }
            files += 1;
            let walked = walk(&file);
            assert!(!walked.checksums.is_empty(), "{}", path.display());
            for (theirs, ours) in walked.checksums {
                assert_eq!(theirs, ours, "{}", path.display());
            }
            if let Err(e) = check(&file) {
                panic!("{}: {e}", path.display());
            }
        }
        assert!(files > 0, "no R2007 drawing in MITCAD_DWG_SAMPLES/a");
    }

    #[test]
    fn literal_order_round_trips() {
        for n in 1..=70 {
            let data: Vec<u8> = (0..n as u8).collect();
            let mut stored = Vec::new();
            store_literals(&data, &mut stored);
            let mut back = Vec::new();
            copy_literals(&stored, &mut back, n);
            assert_eq!(back, data, "{n}");
        }
    }

    #[test]
    fn compression_round_trips() {
        let mut text = Vec::new();
        for i in 0..3000u32 {
            text.extend_from_slice(format!("line {} of {}\n", i % 37, i % 11).as_bytes());
        }
        for data in [
            b"abc".to_vec(),
            b"abcdefghij".to_vec(),
            vec![7u8; 600],
            text,
        ] {
            let packed = compress(&data);
            let size = data.len().max(8);
            let mut back = decompress(&packed, size).unwrap();
            back.truncate(data.len());
            assert_eq!(back, data);
        }
    }

    #[test]
    fn instructions_of_the_specification() {
        // Opcode 0x31, then 0x10: 3 bytes from (0x10 & 0xf8) << 1 + 1 + 1
        // = 34 back, no literals after.
        let mut input = Input { src: &[0x10], i: 0 };
        assert_eq!(input.instruction(0x31).unwrap(), (34, 3, 0x10));
    }

    #[test]
    fn literal_runs_in_the_order_of_the_specification() {
        // Pieces of 2 and 3 bytes reversed, a 16-byte piece's halves
        // swapped (mitcad#563).
        let run = |n: usize| {
            let src: Vec<u8> = (0..n as u8).collect();
            let mut out = Vec::new();
            copy_literals(&src, &mut out, n);
            out
        };
        assert_eq!(run(7), [6, 5, 1, 2, 3, 4, 0]);
        assert_eq!(run(19)[..3], [18, 17, 16]);
        assert_eq!(run(19)[3..], (8..16).chain(0..8).collect::<Vec<u8>>()[..]);
        let mut whole: Vec<u8> = (24..32).collect();
        whole.extend(16..24);
        whole.extend(8..16);
        whole.extend(0..8);
        assert_eq!(run(32), whole);
        // Every run takes each of its bytes once.
        for n in 1..=32 {
            let mut sorted = run(n);
            sorted.sort_unstable();
            assert_eq!(sorted, (0..n as u8).collect::<Vec<u8>>(), "{n}");
        }
    }

    #[test]
    fn a_file_of_its_version_id_only_is_corrupt() {
        // The security flags were indexed directly (mitcad#931): a panic.
        assert!(matches!(
            crate::read(b"AC1021\0"),
            Err(DwgError::Corrupt(_))
        ));
        for v in crate::Version::ALL {
            let mut file = v.id().as_bytes().to_vec();
            file.push(0);
            assert!(crate::read(&file).is_err(), "{v}");
        }
    }

    /// A small drawing's sections: the header variables, no classes, one
    /// object.
    fn small_file(edit: &dyn Fn(&str, &mut [u64; 7])) -> Vec<u8> {
        let mut objects = BTreeMap::new();
        objects.insert(1u64, vec![0u8; 40]);
        write_edited(&HeaderVars::default(), &[], &objects, edit)
    }

    #[test]
    fn a_page_claiming_2_pow_63_bytes_is_corrupt() {
        assert!(read(&small_file(&|_: &str, _: &mut [u64; 7]| {})).is_ok());
        // The header's page decompressed into 2^63 bytes: the capacity
        // overflowed (mitcad#931).
        let file = small_file(&|name: &str, entry: &mut [u64; 7]| {
            if name == container::HEADER {
                entry[3] = 1 << 63;
            }
        });
        match read(&file) {
            Err(DwgError::Corrupt(e)) => assert!(e.contains("claims"), "{e}"),
            other => panic!("{other:?}"),
        }
        // Terabytes, below the overflow: refused as well.
        let file = small_file(&|name: &str, entry: &mut [u64; 7]| {
            if name == container::HEADER {
                entry[3] = 1 << 40;
            }
        });
        assert!(matches!(read(&file), Err(DwgError::Corrupt(_))));
    }

    #[test]
    fn sizes_the_file_gives_allocate_nothing_up_front() {
        // A page that claims more than it holds: the output as the data
        // gives it.
        let packed = compress(b"abcdefghij");
        assert_eq!(
            decompress_bounded(&packed, usize::MAX).unwrap(),
            b"abcdefghij"
        );
        // A block count whose coded size overflows.
        assert!(rs_data(&[0; 255], usize::MAX / 100, 251, true).is_err());
        assert!(rs_data(&[0; 255], usize::MAX / 100, 251, false).is_err());
    }

    #[test]
    fn a_stream_that_starts_with_an_opcode_2x() {
        // The start of a file header as saved (mitcad#563): 0x20, two
        // bytes, 0x02 (two literals), 00 70 (stored in reverse), then 0x70
        // 0x00: 7 bytes from 1 back. Its first field, 0x70, as 8 bytes.
        let src = [0x20, 0x00, 0x00, 0x02, 0x00, 0x70, 0x70, 0x00];
        let out = decompress(&src, 9).unwrap();
        assert_eq!(out, [0x70, 0, 0, 0, 0, 0, 0, 0, 0]);
    }
}
