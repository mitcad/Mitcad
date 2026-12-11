// SPDX-License-Identifier: MIT
//! DCL "implode" data, decompressed: the compression of the body
//! streams of the oldest saves (`Contents/Config-<id>-Body`, a u32 length
//! and then the imploded XT transmit; mitcad#2929). The format as zlib's
//! `contrib/blast` describes it: a byte telling literals coded (1) or plain
//! (0), a byte of the dictionary's size (4, 5 or 6: 1, 2 or 4 KiB), then
//! bits taken from each byte's low end: 0 and a literal, or 1 and a copy of
//! a length (519 ends the data) from a distance back. The Huffman codes are
//! fixed (their bit lengths below, run-length packed: a byte's low four bits
//! a length, its high four the repeats less one), read with each bit
//! inverted.

pub(crate) const MAX_BITS: usize = 13;

/// The literals' code lengths (256 symbols).
const LITERAL_LENGTHS: [u8; 98] = [
    11, 124, 8, 7, 28, 7, 188, 13, 76, 4, 10, 8, 12, 10, 12, 10, 8, 23, 8, 9, 7, 6, 7, 8, 7, 6, 55,
    8, 23, 24, 12, 11, 7, 9, 11, 12, 6, 7, 22, 5, 7, 24, 6, 11, 9, 6, 7, 22, 7, 11, 38, 7, 9, 8,
    25, 11, 8, 11, 9, 12, 8, 12, 5, 38, 5, 38, 5, 11, 7, 5, 6, 21, 6, 10, 53, 8, 7, 24, 10, 27, 44,
    253, 253, 253, 252, 252, 252, 13, 12, 45, 12, 45, 12, 61, 12, 45, 44, 173,
];
/// The lengths' code lengths (16 symbols).
pub(crate) const LENGTH_LENGTHS: [u8; 6] = [2, 35, 36, 53, 38, 23];
/// The distances' code lengths (64 symbols).
const DISTANCE_LENGTHS: [u8; 7] = [2, 20, 53, 230, 247, 151, 248];
/// Each length symbol's base and its extra bits.
const LENGTH_BASE: [usize; 16] = [3, 2, 4, 5, 6, 7, 8, 9, 10, 12, 16, 24, 40, 72, 136, 264];
const LENGTH_EXTRA: [u32; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8];
/// The length that ends the data.
const END: usize = 519;
/// The most an imploded stream gives (a body stream's transmit is
/// kilobytes to megabytes).
const MAX_OUT: usize = 1 << 30;

/// A canonical Huffman code: how many codes of each length, and the
/// symbols in code order.
struct Code {
    count: [u16; MAX_BITS + 1],
    symbol: Vec<u16>,
}

impl Code {
    fn new(packed: &[u8]) -> Code {
        let mut lengths = Vec::new();
        for &b in packed {
            for _ in 0..=(b >> 4) {
                lengths.push(usize::from(b & 15));
            }
        }
        let mut count = [0u16; MAX_BITS + 1];
        for &n in &lengths {
            count[n] += 1;
        }
        let mut offsets = [0usize; MAX_BITS + 1];
        for n in 1..MAX_BITS {
            offsets[n + 1] = offsets[n] + usize::from(count[n]);
        }
        let mut symbol = vec![0u16; lengths.len()];
        for (s, &n) in lengths.iter().enumerate() {
            if n != 0 {
                symbol[offsets[n]] = s as u16;
                offsets[n] += 1;
            }
        }
        Code { count, symbol }
    }
}

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    buffer: u32,
    held: u32,
}

impl Bits<'_> {
    fn bits(&mut self, need: u32) -> Result<u32, String> {
        let mut value = self.buffer;
        while self.held < need {
            let byte = *self
                .data
                .get(self.at)
                .ok_or("imploded data ending before its end code")?;
            value |= u32::from(byte) << self.held;
            self.at += 1;
            self.held += 8;
        }
        self.buffer = value >> need;
        self.held -= need;
        Ok(value & ((1u32 << need) - 1))
    }

    fn decode(&mut self, code: &Code) -> Result<usize, String> {
        let (mut value, mut first, mut index) = (0usize, 0usize, 0usize);
        for n in 1..=MAX_BITS {
            value |= (self.bits(1)? ^ 1) as usize;
            let count = usize::from(code.count[n]);
            if value < first + count {
                return Ok(usize::from(code.symbol[index + value - first]));
            }
            index += count;
            first = (first + count) << 1;
            value <<= 1;
        }
        Err("imploded data with a code too long".into())
    }
}

/// The data imploded in `data`, decompressed.
pub fn explode(data: &[u8]) -> Result<Vec<u8>, String> {
    let literals = Code::new(&LITERAL_LENGTHS);
    let lengths = Code::new(&LENGTH_LENGTHS);
    let distances = Code::new(&DISTANCE_LENGTHS);
    let mut input = Bits {
        data,
        at: 0,
        buffer: 0,
        held: 0,
    };
    let coded = input.bits(8)?;
    let dictionary = input.bits(8)?;
    if coded > 1 || !(4..=6).contains(&dictionary) {
        return Err("not imploded data".into());
    }
    let mut out: Vec<u8> = Vec::with_capacity(data.len() * 2);
    loop {
        if input.bits(1)? == 1 {
            let symbol = input.decode(&lengths)?;
            let length = LENGTH_BASE[symbol] + input.bits(LENGTH_EXTRA[symbol])? as usize;
            if length == END {
                return Ok(out);
            }
            let low = if length == 2 { 2 } else { dictionary };
            let distance = (input.decode(&distances)? << low) + input.bits(low)? as usize + 1;
            if distance > out.len() {
                return Err("imploded data copying from before its start".into());
            }
            if out.len() + length > MAX_OUT {
                return Err("imploded data too large".into());
            }
            for _ in 0..length {
                out.push(out[out.len() - distance]);
            }
        } else {
            let byte = if coded == 1 {
                input.decode(&literals)? as u8
            } else {
                input.bits(8)? as u8
            };
            out.push(byte);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imploded_data_explodes() {
        // The example of zlib's contrib/blast: plain literals, a 1 KiB
        // dictionary, "AI" then a copy of eleven bytes from two back.
        let out = explode(&[0x00, 0x04, 0x82, 0x24, 0x25, 0x8f, 0x80, 0x7f]).unwrap();
        assert_eq!(out, b"AIAIAIAIAIAIA");
        // Plain literals, as the test writer implodes them.
        let text = b"a transmit, imploded and back";
        assert_eq!(explode(&crate::write::imploded(text)).unwrap(), text);
    }

    #[test]
    fn other_data_is_refused() {
        assert!(explode(&[0x78, 0x9c, 0x01, 0x02]).is_err());
        assert!(explode(&[0x00, 0x04]).is_err());
        // A copy from before the start.
        assert!(explode(&[0x00, 0x04, 0xff, 0xff]).is_err());
    }
}
