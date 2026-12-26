// SPDX-License-Identifier: MIT
//! The two containers of `.sldprt`, `.sldasm` and `.slddrw` files, read
//! into named streams:
//!
//! - the older one is a compound file (MS-CFB, `mitcad_cfb`); a stream
//!   whose name ends in `__ZLB` is compressed: a 16-byte id, its size and
//!   its packed size (little-endian ints), and zlib data;
//! - the newer one (version 2015 on) is a sequence of records, each a
//!   4-byte lead, the bytes `14 00 06 00 08 00`, a stamp, the CRC-32 of
//!   the stream, its packed size and size, its name's length (ints), the
//!   name with the two halves of each byte swapped, and the stream as raw
//!   deflate data. A record is taken when it inflates to its size and CRC;
//!   the directory at the end of the file, whose entries look alike, does
//!   not.
//!
//! The XT data the files hold is in compressed blocks inside streams
//! ([`xt_transmits`]): an int length, the 16-byte block id, then pieces
//! of an int size, an int packed size and zlib data (a piece inflates to
//! 1 MiB at most), ended by two zero ints. A partition stream is a block
//! for the partition and one for its deltas; the bodies an imported
//! feature keeps are a block inside its stream.

use std::collections::BTreeMap;
use std::fmt;

/// Why a file could not be read.
#[derive(Clone, Debug, PartialEq)]
pub enum ContainerError {
    /// Neither container.
    Unknown,
    Io(String),
    /// The compound file is damaged.
    Compound(String),
}

impl fmt::Display for ContainerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ContainerError::Unknown => {
                f.write_str("the file is neither of the two known containers")
            }
            ContainerError::Io(e) => f.write_str(e),
            ContainerError::Compound(e) => write!(f, "the file's container is damaged: {e}"),
        }
    }
}

impl std::error::Error for ContainerError {}

/// Which container a file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContainerKind {
    /// A compound file (the format's versions until 2014).
    Compound,
    /// The record container (version 2015 on).
    Records,
}

impl ContainerKind {
    pub fn name(self) -> &'static str {
        match self {
            ContainerKind::Compound => "compound file",
            ContainerKind::Records => "record container",
        }
    }
}

/// A file's streams by name (compressed ones inflated, their `__ZLB`
/// suffix dropped).
pub struct Container {
    pub kind: ContainerKind,
    streams: BTreeMap<String, Vec<u8>>,
    /// Streams that could not be read, with why.
    pub damaged: Vec<(String, String)>,
}

/// The largest stream the reader inflates (a part's partition is a few
/// megabytes).
pub const MAX_STREAM: usize = 1 << 30;

/// The id of the compressed blocks that hold XT data and compressed
/// streams.
pub const BLOCK_ID: [u8; 16] = [
    0x23, 0x1d, 0xd5, 0x71, 0xda, 0x81, 0x48, 0xa2, 0xa8, 0x58, 0x98, 0xb2, 0x1b, 0x89, 0xef, 0x99,
];

const RECORD_MAGIC: [u8; 6] = [0x14, 0x00, 0x06, 0x00, 0x08, 0x00];

fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    let b = d.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// CRC-32 (IEEE 802.3).
pub fn crc32(data: &[u8]) -> u32 {
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut t = [0u32; 256];
        for (i, slot) in t.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 {
                    0xedb8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
            }
            *slot = c;
        }
        t
    });
    let mut crc = 0xffff_ffffu32;
    for &b in data {
        crc = table[((crc ^ u32::from(b)) & 0xff) as usize] ^ (crc >> 8);
    }
    !crc
}

/// Inflates zlib data to at most `limit` bytes.
pub fn inflate_zlib(data: &[u8], limit: usize) -> Result<Vec<u8>, String> {
    miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(data, limit)
        .map_err(|_| "its compressed data is damaged".to_owned())
}

fn inflate_raw(data: &[u8], limit: usize) -> Result<Vec<u8>, String> {
    miniz_oxide::inflate::decompress_to_vec_with_limit(data, limit)
        .map_err(|_| "its compressed data is damaged".to_owned())
}

fn swap_nibbles(b: &[u8]) -> String {
    b.iter().map(|&x| char::from(x.rotate_left(4))).collect()
}

impl Container {
    pub fn open(path: &std::path::Path) -> Result<Container, ContainerError> {
        let data = std::fs::read(path)
            .map_err(|e| ContainerError::Io(format!("{}: {e}", path.display())))?;
        Container::parse(data)
    }

    pub fn parse(data: Vec<u8>) -> Result<Container, ContainerError> {
        if data.starts_with(&mitcad_cfb::SIGNATURE) {
            return Container::compound(data);
        }
        let head = &data[..data.len().min(64)];
        if head.windows(RECORD_MAGIC.len()).any(|w| w == RECORD_MAGIC) {
            return Ok(Container::records(&data));
        }
        Err(ContainerError::Unknown)
    }

    fn compound(data: Vec<u8>) -> Result<Container, ContainerError> {
        let cfb = mitcad_cfb::CompoundFile::parse(data)
            .map_err(|e| ContainerError::Compound(e.to_string()))?;
        let mut streams = BTreeMap::new();
        let mut damaged = Vec::new();
        for (path, entry) in cfb.entries() {
            if entry.kind != mitcad_cfb::EntryKind::Stream {
                continue;
            }
            let name = path.trim_start_matches('/').to_owned();
            let bytes = match cfb.read(entry) {
                Ok(b) => b,
                Err(e) => {
                    damaged.push((name, e.to_string()));
                    continue;
                }
            };
            match name.strip_suffix("__ZLB") {
                Some(plain) => match unzlb(&bytes) {
                    Ok(b) => {
                        streams.insert(plain.to_owned(), b);
                    }
                    Err(e) => damaged.push((plain.to_owned(), e)),
                },
                None => {
                    streams.insert(name, bytes);
                }
            }
        }
        Ok(Container {
            kind: ContainerKind::Compound,
            streams,
            damaged,
        })
    }

    fn records(data: &[u8]) -> Container {
        let mut streams = BTreeMap::new();
        let mut at = 0;
        while let Some(found) = find(data, &RECORD_MAGIC, at) {
            let header = found + RECORD_MAGIC.len();
            let record = (|| {
                let crc = u32_at(data, header + 4)?;
                let packed = usize::try_from(u32_at(data, header + 8)?).ok()?;
                let size = usize::try_from(u32_at(data, header + 12)?).ok()?;
                let name_len = usize::try_from(u32_at(data, header + 16)?).ok()?;
                if name_len == 0 || name_len > 1024 || size > MAX_STREAM {
                    return None;
                }
                let name_at = header + 20;
                let body_at = name_at.checked_add(name_len)?;
                let body = data.get(body_at..body_at.checked_add(packed)?)?;
                let bytes = if packed == 0 {
                    Vec::new()
                } else {
                    inflate_raw(body, size).ok()?
                };
                (bytes.len() == size && crc32(&bytes) == crc).then(|| {
                    (
                        swap_nibbles(&data[name_at..body_at]),
                        bytes,
                        body_at + packed,
                    )
                })
            })();
            match record {
                Some((name, bytes, end)) => {
                    // The first record of a name is the stream.
                    streams.entry(name).or_insert(bytes);
                    at = end;
                }
                None => at = found + 1,
            }
        }
        Container {
            kind: ContainerKind::Records,
            streams,
            damaged: Vec::new(),
        }
    }

    /// A stream by name (compared without case, as the compound file's
    /// names are).
    pub fn get(&self, name: &str) -> Option<&[u8]> {
        self.streams.get(name).map(Vec::as_slice).or_else(|| {
            self.streams
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(name))
                .map(|(_, b)| b.as_slice())
        })
    }

    /// Every stream's name, sorted.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.streams.keys().map(String::as_str)
    }

    /// The streams whose names start with a prefix (without case).
    pub fn with_prefix<'a>(
        &'a self,
        prefix: &'a str,
    ) -> impl Iterator<Item = (&'a str, &'a [u8])> + 'a {
        let lower = prefix.to_ascii_lowercase();
        self.streams
            .iter()
            .filter(move |(n, _)| n.to_ascii_lowercase().starts_with(&lower))
            .map(|(n, b)| (n.as_str(), b.as_slice()))
    }

    /// The format's version from its `_MO_VERSION_<n>` storage (7000 for
    /// the compound files of 2007 to 2014, 12000 on for 2015 and later).
    pub fn version(&self) -> Option<u32> {
        self.names().find_map(|n| {
            n.strip_prefix("_MO_VERSION_")?
                .split('/')
                .next()?
                .parse()
                .ok()
        })
    }
}

fn find(data: &[u8], what: &[u8], from: usize) -> Option<usize> {
    if from >= data.len() {
        return None;
    }
    data[from..]
        .windows(what.len())
        .position(|w| w == what)
        .map(|p| p + from)
}

/// A compound file's compressed stream.
fn unzlb(b: &[u8]) -> Result<Vec<u8>, String> {
    if b.len() < 24 {
        return Ok(Vec::new());
    }
    let size = u32_at(b, 16).unwrap_or(0) as usize;
    let packed = u32_at(b, 20).unwrap_or(0) as usize;
    if packed == 0 || size == 0 {
        return Ok(Vec::new());
    }
    let data = b
        .get(24..24 + packed)
        .ok_or("its compressed data is cut short")?;
    inflate_zlib(data, size.min(MAX_STREAM))
}

/// The contents of the compressed blocks of a stream (each block's
/// pieces joined), in order.
pub fn blocks(stream: &[u8]) -> Vec<Result<Vec<u8>, String>> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(id) = find(stream, &BLOCK_ID, at) {
        if id < 4 {
            at = id + 1;
            continue;
        }
        let total = u32_at(stream, id - 4).unwrap_or(0) as usize;
        let end = (id - 4)
            .saturating_add(4)
            .saturating_add(total)
            .min(stream.len());
        let mut q = id + BLOCK_ID.len();
        let mut joined = Vec::new();
        let mut error = None;
        while q + 8 <= stream.len() {
            let size = u32_at(stream, q).unwrap_or(0) as usize;
            let packed = u32_at(stream, q + 4).unwrap_or(0) as usize;
            q += 8;
            if size == 0 && packed == 0 {
                break;
            }
            let Some(piece) = stream.get(q..q.saturating_add(packed)) else {
                error = Some("a compressed block is cut short".to_owned());
                break;
            };
            if joined.len() + size > MAX_STREAM {
                error = Some("a compressed block is too large".to_owned());
                break;
            }
            match inflate_zlib(piece, size) {
                Ok(b) => joined.extend_from_slice(&b),
                Err(e) => {
                    error = Some(e);
                    break;
                }
            }
            q += packed;
            if q >= end {
                break;
            }
        }
        out.push(match error {
            Some(e) => Err(e),
            None => Ok(joined),
        });
        at = q.max(end).max(id + 1);
    }
    out
}

/// The XT transmits in a stream's blocks: where each `PS` header with a
/// transmit text starts, up to the next one.
pub fn xt_transmits(stream: &[u8]) -> Vec<Result<Vec<u8>, String>> {
    let mut out = Vec::new();
    for block in blocks(stream) {
        let block = match block {
            Ok(b) => b,
            Err(e) => {
                out.push(Err(e));
                continue;
            }
        };
        let mut starts = Vec::new();
        let mut at = 0;
        while let Some(k) = find(&block, b"PS\0\0", at) {
            let n = block
                .get(k + 4..k + 6)
                .map_or(0, |b| usize::from(u16::from_be_bytes([b[0], b[1]])));
            if block
                .get(k + 6..k + 6 + n)
                .is_some_and(|t| t.windows(13).any(|w| w == b"TRANSMIT FILE"))
            {
                starts.push(k);
            }
            at = k + 1;
        }
        for (i, &k) in starts.iter().enumerate() {
            let end = starts.get(i + 1).copied().unwrap_or(block.len());
            out.push(Ok(block[k..end].to_vec()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::write;

    #[test]
    fn both_containers_read_back_their_streams() {
        let streams = [
            ("Contents/Config-0-Partition", b"partition bytes".to_vec()),
            ("swXmlContents/Features", b"<x/>".to_vec()),
            ("Header2", vec![0u8; 3000]),
        ];
        for kind in [ContainerKind::Compound, ContainerKind::Records] {
            let bytes = write::container(kind, &streams);
            let c = Container::parse(bytes).unwrap();
            assert_eq!(c.kind, kind);
            for (name, data) in &streams {
                assert_eq!(c.get(name), Some(data.as_slice()), "{name} in {kind:?}");
            }
            assert_eq!(
                c.get("contents/config-0-partition").map(<[u8]>::len),
                Some(15)
            );
            assert_eq!(
                c.version(),
                Some(if kind == ContainerKind::Compound {
                    7000
                } else {
                    12000
                })
            );
        }
        assert_eq!(
            Container::parse(b"plain text".to_vec()).err(),
            Some(ContainerError::Unknown)
        );
    }

    #[test]
    fn a_damaged_record_is_left_out() {
        let streams = [("A", b"first".to_vec()), ("B", b"second".to_vec())];
        let mut bytes = write::container(ContainerKind::Records, &streams);
        // Spoil the data of A's record (the second: the writer puts the
        // version's history first): its CRC no longer matches.
        let at = bytes
            .windows(RECORD_MAGIC.len())
            .enumerate()
            .filter(|(_, w)| *w == RECORD_MAGIC)
            .nth(1)
            .unwrap()
            .0;
        let body = at + 6 + 20 + 1;
        bytes[body] ^= 0xff;
        let c = Container::parse(bytes).unwrap();
        assert_eq!(c.get("A"), None);
        assert_eq!(c.get("B"), Some(b"second".as_slice()));
    }

    #[test]
    fn blocks_join_their_pieces_and_split_transmits() {
        let part = mitcad_xt::testdata::cube(0.01, false);
        let partition = mitcad_xt::testdata::cylinder(0.005, 0.01, true);
        let mut joined = partition.clone();
        joined.extend_from_slice(&part);
        // Pieces of 100 bytes: one transmit runs over many pieces.
        let stream = write::block(&joined, 100);
        let t = xt_transmits(&stream);
        assert_eq!(t.len(), 2);
        assert_eq!(t[0].as_ref().unwrap(), &partition);
        assert_eq!(t[1].as_ref().unwrap(), &part);
        // Cut short inside the first piece's data (after the block's size,
        // its mark and the piece's two sizes): an error, not a panic, and
        // not the pieces so far.
        let cut = 4 + BLOCK_ID.len() + 8 + 4;
        assert_eq!(
            xt_transmits(&stream[..cut]),
            [Err("a compressed block is cut short".to_owned())]
        );
    }
}
