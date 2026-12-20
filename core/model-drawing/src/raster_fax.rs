// SPDX-License-Identifier: MIT
//! Fax-coded (CCITT) image data decoded (mitcad#5332): a TIFF image whose
//! strips or tiles are each coded on their own cannot be passed on to
//! PDF's `CCITTFaxDecode` as one stream, so [`super::raster_files::tiff`]
//! decodes each block here into one value a pixel and places it.
//!
//! - Modified Huffman (TIFF's compression 2): one-dimensional rows, each
//!   starting on a byte, without end-of-line codes.
//! - Group 3 (T.4, compression 3): each row after its end-of-line code
//!   (fill bits before it skipped); with two-dimensional coding, the bit
//!   after the code says whether the row is one- or two-dimensional.
//! - Group 4 (T.6, compression 4): two-dimensional rows, the first one
//!   against an imaginary white row.
//!
//! The uncompressed mode (an extension code) is not read. Data that ends
//! before the block does leaves the rows it lacks white.

use std::sync::OnceLock;

const BROKEN: &str = "the TIFF image's fax-coded data is broken";

/// How a fax-coded block is coded.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum FaxCoding {
    /// Modified Huffman (TIFF's compression 2).
    Rle,
    /// Group 3 (compression 3), its two-dimensional rows allowed when
    /// `two_d` (bit 0 of TIFF's `T4Options`).
    Group3 { two_d: bool },
    /// Group 4 (compression 4).
    Group4,
}

// --- The run-length codes (T.4's tables 1, 2 and 3) ---

const WHITE_TERMINATING: [&str; 64] = [
    "00110101", "000111", "0111", "1000", "1011", "1100", "1110", "1111", "10011", "10100",
    "00111", "01000", "001000", "000011", "110100", "110101", "101010", "101011", "0100111",
    "0001100", "0001000", "0010111", "0000011", "0000100", "0101000", "0101011", "0010011",
    "0100100", "0011000", "00000010", "00000011", "00011010", "00011011", "00010010", "00010011",
    "00010100", "00010101", "00010110", "00010111", "00101000", "00101001", "00101010", "00101011",
    "00101100", "00101101", "00000100", "00000101", "00001010", "00001011", "01010010", "01010011",
    "01010100", "01010101", "00100100", "00100101", "01011000", "01011001", "01011010", "01011011",
    "01001010", "01001011", "00110010", "00110011", "00110100",
];

/// The white make-up codes of 64 to 1728 pixels, 64 apart.
const WHITE_MAKEUP: [&str; 27] = [
    "11011",
    "10010",
    "010111",
    "0110111",
    "00110110",
    "00110111",
    "01100100",
    "01100101",
    "01101000",
    "01100111",
    "011001100",
    "011001101",
    "011010010",
    "011010011",
    "011010100",
    "011010101",
    "011010110",
    "011010111",
    "011011000",
    "011011001",
    "011011010",
    "011011011",
    "010011000",
    "010011001",
    "010011010",
    "011000",
    "010011011",
];

const BLACK_TERMINATING: [&str; 64] = [
    "0000110111",
    "010",
    "11",
    "10",
    "011",
    "0011",
    "0010",
    "00011",
    "000101",
    "000100",
    "0000100",
    "0000101",
    "0000111",
    "00000100",
    "00000111",
    "000011000",
    "0000010111",
    "0000011000",
    "0000001000",
    "00001100111",
    "00001101000",
    "00001101100",
    "00000110111",
    "00000101000",
    "00000010111",
    "00000011000",
    "000011001010",
    "000011001011",
    "000011001100",
    "000011001101",
    "000001101000",
    "000001101001",
    "000001101010",
    "000001101011",
    "000011010010",
    "000011010011",
    "000011010100",
    "000011010101",
    "000011010110",
    "000011010111",
    "000001101100",
    "000001101101",
    "000011011010",
    "000011011011",
    "000001010100",
    "000001010101",
    "000001010110",
    "000001010111",
    "000001100100",
    "000001100101",
    "000001010010",
    "000001010011",
    "000000100100",
    "000000110111",
    "000000111000",
    "000000100111",
    "000000101000",
    "000001011000",
    "000001011001",
    "000000101011",
    "000000101100",
    "000001011010",
    "000001100110",
    "000001100111",
];

/// The black make-up codes of 64 to 1728 pixels, 64 apart.
const BLACK_MAKEUP: [&str; 27] = [
    "0000001111",
    "000011001000",
    "000011001001",
    "000001011011",
    "000000110011",
    "000000110100",
    "000000110101",
    "0000001101100",
    "0000001101101",
    "0000001001010",
    "0000001001011",
    "0000001001100",
    "0000001001101",
    "0000001110010",
    "0000001110011",
    "0000001110100",
    "0000001110101",
    "0000001110110",
    "0000001110111",
    "0000001010010",
    "0000001010011",
    "0000001010100",
    "0000001010101",
    "0000001011010",
    "0000001011011",
    "0000001100100",
    "0000001100101",
];

/// The make-up codes of 1792 to 2560 pixels, 64 apart, both colours'.
const EXTENDED_MAKEUP: [&str; 13] = [
    "00000001000",
    "00000001100",
    "00000001101",
    "000000010010",
    "000000010011",
    "000000010100",
    "000000010101",
    "000000010110",
    "000000010111",
    "000000011100",
    "000000011101",
    "000000011110",
    "000000011111",
];

/// The bits a run's code is looked up by (the longest code's).
const PEEK: u32 = 13;

/// A colour's run codes by their next [`PEEK`] bits: the code's length
/// (0: no code starts so) and its run.
type RunTable = Vec<(u8, u16)>;

/// The white and the black run tables, made once.
fn run_tables() -> &'static (RunTable, RunTable) {
    static TABLES: OnceLock<(RunTable, RunTable)> = OnceLock::new();
    TABLES.get_or_init(|| {
        let table = |terminating: &[&str], makeup: &[&str]| -> RunTable {
            let mut table = vec![(0u8, 0u16); 1 << PEEK];
            let codes = terminating
                .iter()
                .zip(0u16..)
                .chain(makeup.iter().zip((1u16..).map(|i| 64 * i)))
                .chain(EXTENDED_MAKEUP.iter().zip((28u16..).map(|i| 64 * i)));
            for (bits, run) in codes {
                let length = bits.len() as u32;
                let code = bits
                    .bytes()
                    .fold(0u32, |v, b| (v << 1) | u32::from(b == b'1'));
                let free = PEEK - length;
                for low in 0..(1u32 << free) {
                    table[((code << free) | low) as usize] = (length as u8, run);
                }
            }
            table
        };
        (
            table(&WHITE_TERMINATING, &WHITE_MAKEUP),
            table(&BLACK_TERMINATING, &BLACK_MAKEUP),
        )
    })
}

/// The data's bits, the first one a byte's highest.
struct Bits<'a> {
    data: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    /// The next `n` bits (1 to 24), zeros past the data's end.
    fn peek(&self, n: u32) -> u32 {
        let byte = self.at / 8;
        let word = (0..4).fold(0u32, |v, k| {
            (v << 8) | u32::from(self.data.get(byte + k).copied().unwrap_or(0))
        });
        (word << (self.at % 8)) >> (32 - n)
    }

    fn skip(&mut self, n: u32) {
        self.at += n as usize;
    }

    fn ended(&self) -> bool {
        self.at >= self.data.len() * 8
    }

    /// Whether every bit left is zero (the data's padding).
    fn rest_blank(&self) -> bool {
        let byte = self.at / 8;
        match self.data.get(byte) {
            None => true,
            Some(b) => b << (self.at % 8) == 0 && self.data[byte + 1..].iter().all(|b| *b == 0),
        }
    }

    /// On to the next byte's first bit, unless on one.
    fn align(&mut self) {
        self.at = self.at.div_ceil(8) * 8;
    }
}

/// A run of one colour: its make-up codes and its terminating code.
fn run(bits: &mut Bits, black: bool) -> Result<usize, String> {
    let (white_table, black_table) = run_tables();
    let table = if black { black_table } else { white_table };
    let mut total = 0usize;
    loop {
        let (length, run) = table[bits.peek(PEEK) as usize];
        if length == 0 {
            return Err(BROKEN.to_owned());
        }
        bits.skip(u32::from(length));
        total += usize::from(run);
        if run < 64 {
            return Ok(total);
        }
    }
}

/// A one-dimensional row: its changing elements (where a run ends).
fn row_1d(bits: &mut Bits, columns: usize) -> Result<Vec<usize>, String> {
    let mut changes = Vec::new();
    let (mut at, mut black) = (0usize, false);
    while at < columns {
        at += run(bits, black)?;
        // A run past the row's end, or runs that do not move on.
        if at > columns || changes.len() > 2 * columns + 2 {
            return Err(BROKEN.to_owned());
        }
        changes.push(at);
        black = !black;
    }
    Ok(changes)
}

/// A two-dimensional row's coding mode.
enum Mode {
    Pass,
    Horizontal,
    Vertical(isize),
}

/// The next mode code (T.4's table 4), None for another code (the
/// extension of the uncompressed mode, an end-of-line code, broken data).
fn mode(bits: &mut Bits) -> Option<Mode> {
    let p = bits.peek(7);
    let (length, mode) = if p >> 6 == 1 {
        (1, Mode::Vertical(0))
    } else if p >> 4 == 0b011 {
        (3, Mode::Vertical(1))
    } else if p >> 4 == 0b010 {
        (3, Mode::Vertical(-1))
    } else if p >> 4 == 0b001 {
        (3, Mode::Horizontal)
    } else if p >> 3 == 0b0001 {
        (4, Mode::Pass)
    } else if p >> 1 == 0b00_0011 {
        (6, Mode::Vertical(2))
    } else if p >> 1 == 0b00_0010 {
        (6, Mode::Vertical(-2))
    } else if p == 0b000_0011 {
        (7, Mode::Vertical(3))
    } else if p == 0b000_0010 {
        (7, Mode::Vertical(-3))
    } else {
        return None;
    };
    bits.skip(length);
    Some(mode)
}

/// `b1` and `b2` of the reference row's changing elements `reference`
/// (even ones where it turns black, odd ones where it turns white): the
/// first change after `a0` to the colour other than `black`, and the
/// change after it (the row's end when there is none).
fn b1_b2(reference: &[usize], a0: isize, black: bool, columns: usize) -> (usize, usize) {
    let mut i = reference.partition_point(|c| *c as isize <= a0);
    if i % 2 != usize::from(black) {
        i += 1;
    }
    let at = |k: usize| reference.get(k).copied().unwrap_or(columns);
    (at(i), at(i + 1))
}

/// A two-dimensional row coded against the row above it (`reference`, its
/// changing elements): its own changing elements.
fn row_2d(bits: &mut Bits, reference: &[usize], columns: usize) -> Result<Vec<usize>, String> {
    let mut changes = Vec::new();
    // Before the row's first pixel, white.
    let (mut a0, mut black) = (-1isize, false);
    let end = columns as isize;
    while a0 < end {
        let (b1, b2) = b1_b2(reference, a0, black, columns);
        let start = a0.max(0) as usize;
        match mode(bits).ok_or(BROKEN)? {
            Mode::Pass => a0 = b2 as isize,
            Mode::Horizontal => {
                let a1 = start + run(bits, black)?;
                let a2 = a1 + run(bits, !black)?;
                if a2 > columns || (a2 as isize) <= a0 {
                    return Err(BROKEN.to_owned());
                }
                changes.push(a1);
                changes.push(a2);
                a0 = a2 as isize;
            }
            Mode::Vertical(d) => {
                let a1 = b1 as isize + d;
                if a1 <= a0 || a1 > end {
                    return Err(BROKEN.to_owned());
                }
                changes.push(a1 as usize);
                a0 = a1;
                black = !black;
            }
        }
    }
    Ok(changes)
}

/// A row's pixels (1 black) from its changing elements.
fn paint(changes: &[usize], row: &mut [u8]) {
    let (mut at, mut black) = (0usize, false);
    for c in changes {
        let c = (*c).min(row.len());
        if c > at {
            if black {
                row[at..c].fill(1);
            }
            at = c;
        }
        black = !black;
    }
    if black {
        row[at..].fill(1);
    }
}

/// A row's changing elements from its pixels.
fn changes_of(row: &[u8]) -> Vec<usize> {
    let mut previous = 0u8;
    let mut changes = Vec::new();
    for (x, pixel) in row.iter().enumerate() {
        if *pixel != previous {
            changes.push(x);
            previous = *pixel;
        }
    }
    changes
}

/// A block of fax-coded data (its bits in the order of the coding, the
/// TIFF's fill order undone) decoded: `rows` rows of `columns` pixels,
/// row after row, 1 for a pixel of a black run and 0 for one of a white
/// run.
pub(crate) fn decode(
    data: &[u8],
    coding: FaxCoding,
    columns: usize,
    rows: usize,
) -> Result<Vec<u8>, String> {
    let mut pixels = vec![0u8; columns * rows];
    let mut bits = Bits { data, at: 0 };
    // The row above the first one: white.
    let mut reference: Vec<usize> = Vec::new();
    for y in 0..rows {
        let two_d = match coding {
            FaxCoding::Rle => {
                bits.align();
                false
            }
            FaxCoding::Group3 { two_d } => {
                // Fill bits, then the end-of-line code.
                while bits.peek(12) == 0 && !bits.ended() {
                    bits.skip(1);
                }
                if bits.peek(12) == 1 {
                    bits.skip(12);
                }
                // With two-dimensional coding, a bit tells the row's: 1
                // one-dimensional, 0 two-dimensional.
                two_d && {
                    let one_d = bits.peek(1) == 1;
                    bits.skip(1);
                    !one_d
                }
            }
            FaxCoding::Group4 => true,
        };
        // The data's end: nothing but zeros left, or an end-of-line code
        // (Group 4's end of the block, Group 3's end of the page).
        if bits.ended() || bits.rest_blank() || bits.peek(12) == 1 {
            break;
        }
        let changes = if two_d {
            row_2d(&mut bits, &reference, columns)
        } else {
            row_1d(&mut bits, columns)
        };
        let changes = match changes {
            Ok(changes) => changes,
            // The data cut short: the rows it lacks white.
            Err(_) if bits.ended() || bits.rest_blank() => break,
            Err(e) => return Err(e),
        };
        let row = &mut pixels[y * columns..(y + 1) * columns];
        paint(&changes, row);
        reference = changes_of(row);
    }
    Ok(pixels)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Bits written as `0` and `1` (spaces between them for reading),
    /// packed into bytes, the last one filled with zeros.
    pub(crate) fn packed(bits: &str) -> Vec<u8> {
        let bits: Vec<u8> = bits.bytes().filter(|b| *b != b' ').collect();
        bits.chunks(8)
            .map(|byte| {
                byte.iter()
                    .chain(std::iter::repeat(&b'0'))
                    .take(8)
                    .fold(0u8, |v, b| (v << 1) | u8::from(*b == b'1'))
            })
            .collect()
    }

    /// Rows of `#` (black) and `.` (white) as pixels.
    fn pixels(rows: &[&str]) -> Vec<u8> {
        rows.iter()
            .flat_map(|r| r.bytes().map(|b| u8::from(b == b'#')))
            .collect()
    }

    #[test]
    fn the_run_codes_are_prefix_free() {
        for (terminating, makeup) in [
            (&WHITE_TERMINATING, &WHITE_MAKEUP),
            (&BLACK_TERMINATING, &BLACK_MAKEUP),
        ] {
            let codes: Vec<&str> = terminating
                .iter()
                .chain(makeup.iter())
                .chain(EXTENDED_MAKEUP.iter())
                .copied()
                .collect();
            for (i, a) in codes.iter().enumerate() {
                for (k, b) in codes.iter().enumerate() {
                    assert!(i == k || !b.starts_with(a), "{a} begins {b}");
                }
            }
        }
    }

    #[test]
    fn a_run_reads_its_make_up_and_terminating_codes() {
        // White 1728 + 2560 + 5 = 4293; black 64 + 0.
        let data = packed("010011011 000000011111 1100  0000001111 0000110111");
        let mut bits = Bits { data: &data, at: 0 };
        assert_eq!(run(&mut bits, false).unwrap(), 4293);
        assert_eq!(run(&mut bits, true).unwrap(), 64);
    }

    #[test]
    fn group_4_rows_are_read_in_each_mode() {
        // Row 1 (..###...): horizontal (white 2, black 3), then vertical
        // 0 at the end. Row 2 (...#....): vertical right 1, vertical left
        // 1, vertical 0 at the end.
        // Row 2 against row 1: b1 = 2, a1 = 3 (VR1); black: b1 = 5,
        // a1 = 4 (VL1); white: no change left, a1 = 8 (V0).
        let data = packed("001 0111 10 1   011 010 1");
        let decoded = decode(&data, FaxCoding::Group4, 8, 2).unwrap();
        assert_eq!(decoded, pixels(&["..###...", "...#...."]));
        // A pass: row 2 white where row 1 has a black run.
        // Row 1: ##......  row 2: ........  (row 2: b1 = 0, b2 = 2: pass
        // to 2; b1 = 8 then: vertical 0.)
        let data = packed("001 00110101 11 1   0001 1");
        let decoded = decode(&data, FaxCoding::Group4, 8, 2).unwrap();
        assert_eq!(decoded, pixels(&["##......", "........"]));
    }

    #[test]
    fn group_3_and_modified_huffman_rows_are_read() {
        // Group 3 with two-dimensional rows: an end-of-line code before
        // each row (fill bits before the second), the row's bit after it.
        let data = packed("000000000001 1 1011 011  000 000000000001 0 1 1");
        let decoded = decode(&data, FaxCoding::Group3 { two_d: true }, 8, 2).unwrap();
        assert_eq!(decoded, pixels(&["....####", "....####"]));
        // Modified Huffman: each row on a byte of its own.
        let data = packed("00110101 10 1100 00  1011 011");
        let decoded = decode(&data, FaxCoding::Rle, 8, 2).unwrap();
        assert_eq!(decoded, pixels(&["###.....", "....####"]));
    }

    #[test]
    fn data_cut_short_leaves_its_rows_white_and_broken_data_is_refused() {
        let data = packed("0011011011");
        let decoded = decode(&data, FaxCoding::Group4, 8, 3).unwrap();
        assert_eq!(decoded, pixels(&["....####", "........", "........"]));
        // The extension code of the uncompressed mode.
        let data = packed("0000001111 1 1 1 1 1 1 1 1 1 1 1 1");
        assert!(decode(&data, FaxCoding::Group4, 8, 1).is_err());
    }
}
