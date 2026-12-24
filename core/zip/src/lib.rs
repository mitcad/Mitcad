// SPDX-License-Identifier: MIT
//! Minimal zip reader and writer for the containers Mitcad reads:
//! `.f3d`/`.f3z` and FreeCAD's `.FCStd`.
//!
//! The reader supports what those programs write: the central directory
//! (also ZIP64), local headers, and the methods stored (0), deflate (8) and
//! Zstandard (93). Entries are verified with their CRC-32. One entry
//! decompresses to at most [`DEFAULT_ENTRY_LIMIT`] (256 MiB) unless the
//! caller opts in to a larger limit ([`Archive::read_with_limit`], up to
//! [`LARGE_ENTRY_LIMIT`], for the body blobs and nested documents of
//! `.f3d`/`.f3z` files and other large payloads), and an entry that
//! declares more than [`MAX_EXPANSION_RATIO`] times its compressed size is
//! refused before it is decompressed (mitcad#923). Encryption and
//! multi-disk archives are not supported. Explicit Zstandard history windows must fit the larger of the
//! remaining declared output and 8 MiB, and must not exceed 100 MiB;
//! unnecessarily large windows are rejected before decoding. Single-segment
//! frames must fit the remaining output. The [`Writer`] writes stored and
//! deflated entries (test files, and files Mitcad writes), stored ones
//! also aligned (USDZ packages: each file's data at a multiple of 64
//! bytes, padded in the local header's extra field), and deflated entries
//! whose data comes in pieces ([`Writer::deflate_entry`], mitcad#5116: a
//! large 3MF model part compressed as it is written, never held whole).

use std::fmt;

use miniz_oxide::deflate::core::{
    CompressorOxide, TDEFLFlush, TDEFLStatus, compress_to_output, create_comp_flags_from_zip_params,
};

/// Compression method of a zip entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Stored,
    Deflate,
    Zstd,
    Other(u16),
}

impl Method {
    fn from_code(code: u16) -> Self {
        match code {
            0 => Method::Stored,
            8 => Method::Deflate,
            93 => Method::Zstd,
            other => Method::Other(other),
        }
    }

    pub fn code(self) -> u16 {
        match self {
            Method::Stored => 0,
            Method::Deflate => 8,
            Method::Zstd => 93,
            Method::Other(code) => code,
        }
    }
}

impl fmt::Display for Method {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Method::Stored => f.write_str("stored"),
            Method::Deflate => f.write_str("deflate"),
            Method::Zstd => f.write_str("zstd"),
            Method::Other(code) => write!(f, "method {code}"),
        }
    }
}

/// Error while reading the container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZipError {
    /// No end-of-central-directory record: not a zip file.
    NotZip,
    /// A record lies outside the file or has a wrong signature.
    Corrupt(String),
    /// The entry uses a feature this reader does not implement.
    Unsupported(String),
    /// Decompression failed.
    Decompress(String),
    /// The entry's CRC-32 does not match its data.
    Crc {
        name: String,
    },
    NotFound(String),
    /// Writing: the archive's memory could not grow for the named entry
    /// (mitcad#5116, [`Writer::deflate_entry`]).
    OutOfMemory(String),
}

impl fmt::Display for ZipError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ZipError::NotZip => f.write_str("not a zip file (no end of central directory)"),
            ZipError::Corrupt(what) => write!(f, "corrupt zip: {what}"),
            ZipError::Unsupported(what) => write!(f, "unsupported zip feature: {what}"),
            ZipError::Decompress(what) => write!(f, "decompression failed: {what}"),
            ZipError::Crc { name } => write!(f, "CRC-32 mismatch in {name}"),
            ZipError::NotFound(name) => write!(f, "no entry named {name}"),
            ZipError::OutOfMemory(name) => write!(f, "not enough memory to write {name}"),
        }
    }
}

impl std::error::Error for ZipError {}

/// One entry of the central directory.
#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub method: Method,
    pub compressed_size: u64,
    pub size: u64,
    pub crc32: u32,
    pub flags: u16,
    /// The central directory's "version made by" (its high byte the system:
    /// 3 is Unix).
    pub version_made_by: u16,
    /// The central directory's external file attributes (on Unix the mode
    /// in the high 16 bits).
    pub external_attributes: u32,
    local_header_offset: u64,
}

impl Entry {
    pub fn is_dir(&self) -> bool {
        self.name.ends_with('/')
    }

    /// The Unix mode of an entry made on Unix (None: another system, or no
    /// mode recorded).
    pub fn unix_mode(&self) -> Option<u32> {
        let mode = self.external_attributes >> 16;
        (self.version_made_by >> 8 == 3 && mode != 0).then_some(mode)
    }

    /// Whether the entry is a symbolic link (or another special file: a
    /// device, a pipe, a socket) by its Unix mode; a plain file or folder,
    /// or an entry without a Unix mode, is not.
    pub fn is_special(&self) -> bool {
        const KIND: u32 = 0o170_000;
        const FILE: u32 = 0o100_000;
        const FOLDER: u32 = 0o040_000;
        self.unix_mode()
            .is_some_and(|mode| !matches!(mode & KIND, 0 | FILE | FOLDER))
    }
}

/// A zip archive held in memory.
pub struct Archive {
    data: Vec<u8>,
    entries: Vec<Entry>,
}

/// Upper bound for one decompressed entry read with [`Archive::read`]: an
/// entry is held whole in memory, so a few-MB archive must not be able to
/// declare gigabytes (mitcad#923). Most entries of the files Mitcad reads
/// stay far below it; the callers opt in to [`LARGE_ENTRY_LIMIT`] for
/// those that may not (the body blobs, `.f3z` documents and design streams
/// of `.f3d` files, mitcad#5136).
pub const DEFAULT_ENTRY_LIMIT: u64 = 256 << 20;

/// The largest limit a caller may opt in to with
/// [`Archive::read_with_limit`] (sizes up to `0xFFFF_FFFE` need no ZIP64).
pub const LARGE_ENTRY_LIMIT: u64 = 4 << 30;

/// The most an entry may declare per compressed byte: deflate's own
/// ceiling (each 258-byte match costs at least two bits), so no valid
/// deflate entry is refused. The Zstandard entries of real files stay below
/// 100:1, so an entry that declares more is damaged or hostile and is
/// refused before it is decompressed (mitcad#923).
pub const MAX_EXPANSION_RATIO: u64 = 1032;

/// Entries up to this size skip the ratio check: they cannot exhaust
/// memory, and a Zstandard run of equal bytes legitimately packs a few KB
/// into a dozen bytes.
const RATIO_CHECK_FLOOR: u64 = 1 << 20;

// The positions come from the file (a ZIP64 locator's or extra field's
// 64-bit offsets), so the end of a field is added with a check: a
// position near the top of the address space is no field (mitcad#939).
fn u16_at(data: &[u8], pos: usize) -> Option<u16> {
    data.get(pos..pos.checked_add(2)?)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn u32_at(data: &[u8], pos: usize) -> Option<u32> {
    data.get(pos..pos.checked_add(4)?)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn u64_at(data: &[u8], pos: usize) -> Option<u64> {
    data.get(pos..pos.checked_add(8)?).map(|b| {
        let mut a = [0u8; 8];
        a.copy_from_slice(b);
        u64::from_le_bytes(a)
    })
}

fn corrupt(what: &str) -> ZipError {
    ZipError::Corrupt(what.to_string())
}

const EOCD_SIG: u32 = 0x0605_4b50;
const ZIP64_LOCATOR_SIG: u32 = 0x0706_4b50;
const ZIP64_EOCD_SIG: u32 = 0x0606_4b50;
const CENTRAL_SIG: u32 = 0x0201_4b50;
const LOCAL_SIG: u32 = 0x0403_4b50;

/// A whole file, read a piece at a time: each piece is a step of the read
/// (`mitcad_reading`, mitcad#6090), so that a large file on a slow disk
/// shows its progress and can be stopped.
fn read_file(path: &std::path::Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    const PIECE: u64 = 4 << 20;
    let mut file = std::fs::File::open(path)?;
    let size = file.metadata().map_or(0, |m| m.len());
    let mut data = Vec::new();
    // (As `std::fs::read`: the whole size at once, an error when it does
    // not fit; one byte more finds the end without growing.)
    data.try_reserve_exact(usize::try_from(size).unwrap_or(0).saturating_add(1))?;
    loop {
        mitcad_reading::step();
        if file.by_ref().take(PIECE).read_to_end(&mut data)? == 0 {
            return Ok(data);
        }
    }
}

impl Archive {
    /// Reads the central directory of a zip file held in memory.
    pub fn new(data: Vec<u8>) -> Result<Self, ZipError> {
        let entries = read_central_directory(&data)?;
        Ok(Archive { data, entries })
    }

    pub fn open(path: &std::path::Path) -> Result<Self, ZipError> {
        let data =
            read_file(path).map_err(|e| ZipError::Corrupt(format!("cannot read file: {e}")))?;
        Archive::new(data)
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn find(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.name == name)
    }

    pub fn read_by_name(&self, name: &str) -> Result<Vec<u8>, ZipError> {
        let entry = self
            .find(name)
            .ok_or_else(|| ZipError::NotFound(name.to_string()))?;
        self.read(entry)
    }

    /// [`Archive::read_by_name`] with the limit of
    /// [`Archive::read_with_limit`].
    pub fn read_by_name_with_limit(&self, name: &str, limit: u64) -> Result<Vec<u8>, ZipError> {
        let entry = self
            .find(name)
            .ok_or_else(|| ZipError::NotFound(name.to_string()))?;
        self.read_with_limit(entry, limit)
    }

    /// Where the entry's stored bytes start in the archive (after its local
    /// header, name and extra field).
    pub fn data_offset(&self, entry: &Entry) -> Result<usize, ZipError> {
        let pos = usize::try_from(entry.local_header_offset)
            .map_err(|_| corrupt("local header offset"))?;
        if u32_at(&self.data, pos) != Some(LOCAL_SIG) {
            return Err(corrupt("local header signature"));
        }
        let name_len =
            u16_at(&self.data, pos + 26).ok_or_else(|| corrupt("local header"))? as usize;
        let extra_len =
            u16_at(&self.data, pos + 28).ok_or_else(|| corrupt("local header"))? as usize;
        Ok(pos + 30 + name_len + extra_len)
    }

    /// The entry's stored (possibly compressed) bytes.
    pub fn raw(&self, entry: &Entry) -> Result<&[u8], ZipError> {
        let start = self.data_offset(entry)?;
        let len = usize::try_from(entry.compressed_size).map_err(|_| corrupt("entry size"))?;
        self.data
            .get(
                start
                    ..start
                        .checked_add(len)
                        .ok_or_else(|| corrupt("entry size"))?,
            )
            .ok_or_else(|| corrupt("entry data outside the file"))
    }

    /// Decompresses an entry and checks its CRC-32. The entry may declare
    /// at most [`DEFAULT_ENTRY_LIMIT`] bytes; see
    /// [`Archive::read_with_limit`] for larger ones.
    pub fn read(&self, entry: &Entry) -> Result<Vec<u8>, ZipError> {
        self.read_with_limit(entry, DEFAULT_ENTRY_LIMIT)
    }

    /// [`Archive::read`] of an entry that may declare up to `limit` bytes
    /// (at most [`LARGE_ENTRY_LIMIT`]): the explicit opt-in for payloads
    /// that are legitimately large, such as the body blobs of a design.
    /// The ratio check ([`MAX_EXPANSION_RATIO`]) applies whatever the
    /// limit, so the output stays proportional to the archive's size.
    pub fn read_with_limit(&self, entry: &Entry, limit: u64) -> Result<Vec<u8>, ZipError> {
        if entry.flags & 1 != 0 {
            return Err(ZipError::Unsupported(format!(
                "encrypted entry {}",
                entry.name
            )));
        }
        check_declared_size(entry, limit)?;
        let size = usize::try_from(entry.size)
            .map_err(|_| ZipError::Unsupported(format!("entry {} is too large", entry.name)))?;
        mitcad_reading::step();
        let raw = self.raw(entry)?;
        let size_mismatch = |actual| {
            ZipError::Decompress(format!(
                "{}: expected {size} bytes, got {actual}",
                entry.name
            ))
        };
        let data = match entry.method {
            Method::Stored if raw.len() != size => return Err(size_mismatch(raw.len())),
            Method::Stored => raw.to_vec(),
            Method::Deflate => miniz_oxide::inflate::decompress_to_vec_with_limit(raw, size)
                .map_err(|e| {
                    ZipError::Decompress(format!("{}: deflate {:?}", entry.name, e.status))
                })?,
            Method::Zstd => decompress_zstd(raw, size)
                .map_err(|e| ZipError::Decompress(format!("{}: zstd {e}", entry.name)))?,
            Method::Other(code) => {
                return Err(ZipError::Unsupported(format!(
                    "compression method {code} in {}",
                    entry.name
                )));
            }
        };
        if data.len() != size {
            return Err(size_mismatch(data.len()));
        }
        if crc32(&data) != entry.crc32 {
            return Err(ZipError::Crc {
                name: entry.name.clone(),
            });
        }
        Ok(data)
    }
}

/// Refuses, before anything is decompressed, an entry that declares more
/// than `limit` (itself at most [`LARGE_ENTRY_LIMIT`]) or more than
/// [`MAX_EXPANSION_RATIO`] bytes per compressed byte.
fn check_declared_size(entry: &Entry, limit: u64) -> Result<(), ZipError> {
    let limit = limit.min(LARGE_ENTRY_LIMIT);
    if entry.size > limit {
        return Err(ZipError::Unsupported(format!(
            "entry {} declares {} bytes, more than the limit of {limit}",
            entry.name, entry.size
        )));
    }
    if entry.size > RATIO_CHECK_FLOOR
        && entry.size / entry.compressed_size.max(1) > MAX_EXPANSION_RATIO
    {
        return Err(ZipError::Corrupt(format!(
            "entry {} declares {} bytes from {} compressed bytes, \
             more than {MAX_EXPANSION_RATIO}:1",
            entry.name, entry.size, entry.compressed_size
        )));
    }
    Ok(())
}

fn decompress_zstd(raw: &[u8], size: usize) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    decompress_zstd_into(raw, size, &mut out)?;
    Ok(out)
}

/// ruzstd 0.9.1 retains the entire advertised history before returning bytes.
/// Check explicit windows before initializing it: a tiny unknown-size frame
/// must not force an arbitrarily large internal allocation. Encoders choose
/// the window by their level, not by the content (2 MiB in the files of
/// `.f3d` writers, up to 8 MiB at the standard levels), so a window up to
/// 8 MiB is taken whatever the remaining output; a larger one must fit it.
fn check_zstd_window(raw: &[u8], remaining: usize) -> Result<(), String> {
    const MAX_WINDOW: u64 = 100 * 1024 * 1024;
    const MAX_BLOCK: usize = 8 * 1024 * 1024;
    if raw.starts_with(&[0x28, 0xb5, 0x2f, 0xfd])
        && let Some(&descriptor) = raw.get(4)
        && descriptor & 0x20 == 0
        && let Some(&window_descriptor) = raw.get(5)
    {
        // Zstandard's Window_Descriptor: exponent in bits 7..3, mantissa
        // in bits 2..0. Single-segment frames use their known content size.
        let base = 1u64 << (10 + (window_descriptor >> 3));
        let window = base + (base / 8) * u64::from(window_descriptor & 7);
        let budget = remaining.max(MAX_BLOCK) as u64;
        if window > MAX_WINDOW || window > budget {
            return Err(format!(
                "unsupported history window {window} for output budget {remaining}"
            ));
        }
    }
    Ok(())
}

/// Keep the destination available on error so tests can inspect the actual
/// output budget. The limit is cumulative across frames, plus one sentinel
/// byte to detect overflow even when no frame content size was recorded.
fn decompress_zstd_into(raw: &[u8], size: usize, out: &mut Vec<u8>) -> Result<(), String> {
    use std::io::Read;
    let mut rest = raw;
    let mut buffer = [0u8; 8192];
    // An entry may hold several concatenated frames.
    while !rest.is_empty() {
        check_zstd_window(rest, size.saturating_sub(out.len()))?;
        let mut decoder =
            ruzstd::decoding::StreamingDecoder::new(&mut rest).map_err(|e| e.to_string())?;
        // ruzstd retains a frame's history window internally. Reject a known
        // oversized frame before any blocks are decoded into that window.
        if decoder.decoder.content_size() > size.saturating_sub(out.len()) as u64 {
            return Err("more data than the entry size".to_string());
        }
        loop {
            mitcad_reading::tick();
            let remaining = size.saturating_sub(out.len());
            let request = buffer.len().min(remaining.saturating_add(1));
            let read = match decoder.read(&mut buffer[..request]) {
                Ok(read) => read,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e.to_string()),
            };
            if read == 0 {
                break;
            }
            // Grow geometrically, capped at the cumulative budget rather
            // than letting Vec round a near-boundary allocation upwards.
            let needed = out.len() + read;
            if needed > out.capacity() {
                let capacity = needed
                    .max(out.capacity().saturating_mul(2))
                    .min(size.saturating_add(1));
                out.try_reserve_exact(capacity - out.len())
                    .map_err(|e| e.to_string())?;
            }
            out.extend_from_slice(&buffer[..read]);
            if out.len() > size {
                return Err("more data than the entry size".to_string());
            }
        }
    }
    Ok(())
}

fn read_central_directory(data: &[u8]) -> Result<Vec<Entry>, ZipError> {
    // The end record is at most 22 + 65535 bytes from the end.
    let min = data.len().saturating_sub(22 + 0xffff);
    let eocd = (min..=data.len().saturating_sub(22))
        .rev()
        .find(|&pos| u32_at(data, pos) == Some(EOCD_SIG))
        .ok_or(ZipError::NotZip)?;
    let mut count = u64::from(u16_at(data, eocd + 10).ok_or(ZipError::NotZip)?);
    let mut cd_size = u64::from(u32_at(data, eocd + 12).ok_or(ZipError::NotZip)?);
    let mut cd_offset = u64::from(u32_at(data, eocd + 16).ok_or(ZipError::NotZip)?);
    if count == 0xffff || cd_size == 0xffff_ffff || cd_offset == 0xffff_ffff {
        // ZIP64: the locator precedes the end record.
        let loc = eocd
            .checked_sub(20)
            .ok_or_else(|| corrupt("ZIP64 locator"))?;
        if u32_at(data, loc) != Some(ZIP64_LOCATOR_SIG) {
            return Err(corrupt("ZIP64 locator signature"));
        }
        let rec = u64_at(data, loc + 8).ok_or_else(|| corrupt("ZIP64 locator"))? as usize;
        if u32_at(data, rec) != Some(ZIP64_EOCD_SIG) {
            return Err(corrupt("ZIP64 end record signature"));
        }
        count = u64_at(data, rec + 32).ok_or_else(|| corrupt("ZIP64 end record"))?;
        cd_size = u64_at(data, rec + 40).ok_or_else(|| corrupt("ZIP64 end record"))?;
        cd_offset = u64_at(data, rec + 48).ok_or_else(|| corrupt("ZIP64 end record"))?;
    }
    if cd_offset.saturating_add(cd_size) > data.len() as u64 {
        return Err(corrupt("central directory outside the file"));
    }
    let mut entries = Vec::new();
    let mut pos = cd_offset as usize;
    for _ in 0..count {
        if u32_at(data, pos) != Some(CENTRAL_SIG) {
            return Err(corrupt("central directory signature"));
        }
        let field16 =
            |off: usize| u16_at(data, pos + off).ok_or_else(|| corrupt("central directory"));
        let field32 =
            |off: usize| u32_at(data, pos + off).ok_or_else(|| corrupt("central directory"));
        let version_made_by = field16(4)?;
        let flags = field16(8)?;
        let method = Method::from_code(field16(10)?);
        let crc = field32(16)?;
        let mut compressed_size = u64::from(field32(20)?);
        let mut size = u64::from(field32(24)?);
        let name_len = field16(28)? as usize;
        let extra_len = field16(30)? as usize;
        let comment_len = field16(32)? as usize;
        let external_attributes = field32(38)?;
        let mut offset = u64::from(field32(42)?);
        let name_bytes = data
            .get(pos + 46..pos + 46 + name_len)
            .ok_or_else(|| corrupt("entry name"))?;
        let extra = data
            .get(pos + 46 + name_len..pos + 46 + name_len + extra_len)
            .ok_or_else(|| corrupt("extra field"))?;
        // ZIP64 extended information: the 64-bit values of the fields that
        // were saturated, in this order.
        let mut e = 0;
        while e + 4 <= extra.len() {
            let id = u16_at(extra, e).unwrap_or(0);
            let len = u16_at(extra, e + 2).unwrap_or(0) as usize;
            let body = extra.get(e + 4..e + 4 + len).unwrap_or(&[]);
            if id == 1 {
                let mut b = 0;
                let mut take = |v: &mut u64| {
                    if *v == 0xffff_ffff
                        && let Some(x) = u64_at(body, b)
                    {
                        *v = x;
                        b += 8;
                    }
                };
                take(&mut size);
                take(&mut compressed_size);
                take(&mut offset);
            }
            e += 4 + len;
        }
        let name = decode_name(name_bytes, flags & (1 << 11) != 0);
        entries.push(Entry {
            name,
            method,
            compressed_size,
            size,
            crc32: crc,
            flags,
            version_made_by,
            external_attributes,
            local_header_offset: offset,
        });
        pos += 46 + name_len + extra_len + comment_len;
    }
    Ok(entries)
}

/// Names are UTF-8 when flag bit 11 is set, otherwise code page 437. Valid
/// UTF-8 is accepted in both cases (some writers omit the flag).
fn decode_name(bytes: &[u8], utf8_flag: bool) -> String {
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    if utf8_flag {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    bytes
        .iter()
        .map(|&b| {
            if b < 0x80 {
                b as char
            } else {
                CP437_HIGH[(b - 0x80) as usize]
            }
        })
        .collect()
}

const CP437_HIGH: [char; 128] = [
    'Ç', 'ü', 'é', 'â', 'ä', 'à', 'å', 'ç', 'ê', 'ë', 'è', 'ï', 'î', 'ì', 'Ä', 'Å', 'É', 'æ', 'Æ',
    'ô', 'ö', 'ò', 'û', 'ù', 'ÿ', 'Ö', 'Ü', '¢', '£', '¥', '₧', 'ƒ', 'á', 'í', 'ó', 'ú', 'ñ', 'Ñ',
    'ª', 'º', '¿', '⌐', '¬', '½', '¼', '¡', '«', '»', '░', '▒', '▓', '│', '┤', '╡', '╢', '╖', '╕',
    '╣', '║', '╗', '╝', '╜', '╛', '┐', '└', '┴', '┬', '├', '─', '┼', '╞', '╟', '╚', '╔', '╩', '╦',
    '╠', '═', '╬', '╧', '╨', '╤', '╥', '╙', '╘', '╒', '╓', '╫', '╪', '┘', '┌', '█', '▄', '▌', '▐',
    '▀', 'α', 'ß', 'Γ', 'π', 'Σ', 'σ', 'µ', 'τ', 'Φ', 'Θ', 'Ω', 'δ', '∞', 'φ', 'ε', '∩', '≡', '±',
    '≥', '≤', '⌠', '⌡', '÷', '≈', '°', '∙', '·', '√', 'ⁿ', '²', '■', '\u{a0}',
];

/// CRC-32 (IEEE 802.3, as used by zip).
pub fn crc32(data: &[u8]) -> u32 {
    !crc32_update(CRC_START, data)
}

fn crc32_table() -> &'static [u32; 256] {
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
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
    })
}

/// The running state of a CRC-32 before any data: [`crc32_update`] takes it
/// on piece by piece, and the CRC is the state inverted at the end.
const CRC_START: u32 = 0xffff_ffff;

/// A CRC-32's running state `crc` taken on over `data`.
fn crc32_update(mut crc: u32, data: &[u8]) -> u32 {
    let table = crc32_table();
    for &b in data {
        crc = table[((crc ^ u32::from(b)) & 0xff) as usize] ^ (crc >> 8);
    }
    crc
}

/// Writes a zip archive in memory: stored or deflated entries, without
/// ZIP64 (each entry and the archive below 4 GiB, at most 65535 entries).
#[derive(Debug, Default)]
pub struct Writer {
    out: Vec<u8>,
    central: Vec<u8>,
    count: u16,
}

impl Writer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an entry, stored or compressed with deflate (`Method::Stored`
    /// or `Method::Deflate`).
    pub fn add(&mut self, name: &str, data: &[u8], method: Method) -> Result<(), ZipError> {
        self.add_entry(name, data, method, 1, None)
    }

    /// Adds a regular executable with Unix 0755 permissions, for local
    /// application bundles. Ordinary archive entries retain their metadata.
    pub fn add_executable(
        &mut self,
        name: &str,
        data: &[u8],
        method: Method,
    ) -> Result<(), ZipError> {
        self.add_entry(name, data, method, 1, Some(0o100755))
    }

    /// Adds an entry with the Unix mode `mode` (its kind and permissions,
    /// as `0o120777` for a symbolic link): the tests of readers that refuse
    /// such entries.
    pub fn add_with_unix_mode(
        &mut self,
        name: &str,
        data: &[u8],
        method: Method,
        mode: u32,
    ) -> Result<(), ZipError> {
        self.add_entry(name, data, method, 1, Some(mode))
    }

    /// Adds a stored entry whose data starts at a multiple of `alignment`
    /// bytes from the archive's start (a USDZ package's files are 64-byte
    /// aligned): the local header's extra field pads it, as one field of
    /// the unreserved id 0x1986 (the central directory has no padding).
    pub fn add_aligned(
        &mut self,
        name: &str,
        data: &[u8],
        alignment: usize,
    ) -> Result<(), ZipError> {
        self.add_entry(name, data, Method::Stored, alignment.max(1), None)
    }

    fn add_entry(
        &mut self,
        name: &str,
        data: &[u8],
        method: Method,
        alignment: usize,
        unix_mode: Option<u32>,
    ) -> Result<(), ZipError> {
        let too_large = || ZipError::Unsupported(format!("{name}: too large without ZIP64"));
        let packed = match method {
            Method::Stored => data.to_vec(),
            Method::Deflate => miniz_oxide::deflate::compress_to_vec(data, 6),
            other => return Err(ZipError::Unsupported(format!("writing {other} entries"))),
        };
        let size = u32::try_from(data.len()).map_err(|_| too_large())?;
        let packed_size = u32::try_from(packed.len()).map_err(|_| too_large())?;
        let offset = u32::try_from(self.out.len()).map_err(|_| too_large())?;
        let name_len = u16::try_from(name.len()).map_err(|_| too_large())?;
        self.count = self
            .count
            .checked_add(1)
            .ok_or_else(|| ZipError::Unsupported("more than 65535 entries".to_owned()))?;
        // Bit 11: the name is UTF-8.
        let flags: u16 = if name.is_ascii() { 0 } else { 1 << 11 };
        let crc = crc32(data);
        // Padding of the data to the alignment: an extra field of at least
        // its 4-byte header.
        let unpadded = self.out.len() + 30 + name.len();
        let mut padding = (alignment - unpadded % alignment) % alignment;
        if padding > 0 && padding < 4 {
            padding += alignment;
        }
        let padding = u16::try_from(padding).map_err(|_| too_large())?;
        let header = Header {
            name,
            name_len,
            flags,
            method,
            crc,
            packed_size,
            size,
            padding,
            unix_mode,
            offset,
        };
        header.push(&mut self.out, false);
        self.out.extend_from_slice(&packed);
        header.push(&mut self.central, true);
        Ok(())
    }

    /// Starts a deflated entry whose data comes in pieces (mitcad#5116):
    /// [`DeflateEntry::write`] compresses each piece straight into the
    /// archive, so that a large entry (a 3MF file's model part of
    /// thousands of bodies) is never held whole, nor its compressed copy
    /// twice; [`DeflateEntry::finish`] ends it. Until then the archive has
    /// no other entry added. The entry, like the archive, stays below
    /// 4 GiB (no ZIP64), and when the archive's memory cannot grow the
    /// entry stops with [`ZipError::OutOfMemory`] instead of the process
    /// aborting; after an error the writer is not to be used further.
    pub fn deflate_entry(&mut self, name: &str) -> Result<DeflateEntry<'_>, ZipError> {
        let too_large = || ZipError::Unsupported(format!("{name}: too large without ZIP64"));
        u32::try_from(self.out.len()).map_err(|_| too_large())?;
        u16::try_from(name.len()).map_err(|_| too_large())?;
        if self.count == u16::MAX {
            return Err(ZipError::Unsupported("more than 65535 entries".to_owned()));
        }
        let header_at = self.out.len();
        // The local header without the CRC and the sizes, which `finish`
        // writes over it.
        let header = Header::local_of(name, 0, 0, 0, header_at);
        header.push(&mut self.out, false);
        let data_at = self.out.len();
        let flags = create_comp_flags_from_zip_params(6, 0, 0);
        Ok(DeflateEntry {
            name: name.to_owned(),
            out: &mut self.out,
            central: &mut self.central,
            count: &mut self.count,
            header_at,
            data_at,
            compressor: Box::new(CompressorOxide::new(flags)),
            crc: CRC_START,
            size: 0,
        })
    }

    /// The archive: the entries, the central directory and its end record.
    pub fn finish(self) -> Result<Vec<u8>, ZipError> {
        let Writer {
            mut out,
            central,
            count,
        } = self;
        let too_large = || ZipError::Unsupported("archive too large without ZIP64".to_owned());
        let offset = u32::try_from(out.len()).map_err(|_| too_large())?;
        let size = u32::try_from(central.len()).map_err(|_| too_large())?;
        out.extend_from_slice(&central);
        out.extend_from_slice(&EOCD_SIG.to_le_bytes());
        out.extend_from_slice(&[0u8; 4]); // disk numbers
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // comment length
        Ok(out)
    }
}

/// A zip header's fields: an entry's local header (before its data) or its
/// record in the central directory.
struct Header<'a> {
    name: &'a str,
    name_len: u16,
    flags: u16,
    method: Method,
    crc: u32,
    packed_size: u32,
    size: u32,
    /// The local header's extra field of padding (alignment), 0 for none.
    padding: u16,
    unix_mode: Option<u32>,
    /// Where the local header starts in the archive.
    offset: u32,
}

impl<'a> Header<'a> {
    /// The header of a deflated entry without padding or Unix mode (a
    /// streamed [`DeflateEntry`]), whose name and offset are known to fit.
    fn local_of(name: &'a str, crc: u32, packed_size: u32, size: u32, offset: usize) -> Self {
        Header {
            name,
            name_len: name.len() as u16,
            // Bit 11: the name is UTF-8.
            flags: if name.is_ascii() { 0 } else { 1 << 11 },
            method: Method::Deflate,
            crc,
            packed_size,
            size,
            padding: 0,
            unix_mode: None,
            offset: offset as u32,
        }
    }

    fn push(&self, buf: &mut Vec<u8>, central: bool) {
        buf.extend_from_slice(&(if central { CENTRAL_SIG } else { LOCAL_SIG }).to_le_bytes());
        if central {
            // Host 3 identifies Unix permission bits in external attributes.
            let made_by = if self.unix_mode.is_some() {
                0x0314u16
            } else {
                20u16
            };
            buf.extend_from_slice(&made_by.to_le_bytes());
        }
        buf.extend_from_slice(&20u16.to_le_bytes()); // version needed
        buf.extend_from_slice(&self.flags.to_le_bytes());
        buf.extend_from_slice(&self.method.code().to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes()); // time
        buf.extend_from_slice(&0x21u16.to_le_bytes()); // date: 1980-01-01
        buf.extend_from_slice(&self.crc.to_le_bytes());
        buf.extend_from_slice(&self.packed_size.to_le_bytes());
        buf.extend_from_slice(&self.size.to_le_bytes());
        buf.extend_from_slice(&self.name_len.to_le_bytes());
        let extra = if central { 0 } else { self.padding };
        buf.extend_from_slice(&extra.to_le_bytes()); // extra field length
        if central {
            buf.extend_from_slice(&[0u8; 6]); // comment length, disk, internal attributes
            buf.extend_from_slice(&(self.unix_mode.unwrap_or(0) << 16).to_le_bytes());
            buf.extend_from_slice(&self.offset.to_le_bytes());
        }
        buf.extend_from_slice(self.name.as_bytes());
        if extra > 0 {
            buf.extend_from_slice(&0x1986u16.to_le_bytes());
            buf.extend_from_slice(&(extra - 4).to_le_bytes());
            buf.resize(buf.len() + usize::from(extra) - 4, 0);
        }
    }
}

/// A deflated entry of a [`Writer`] being written in pieces
/// ([`Writer::deflate_entry`], mitcad#5116).
pub struct DeflateEntry<'a> {
    name: String,
    out: &'a mut Vec<u8>,
    central: &'a mut Vec<u8>,
    count: &'a mut u16,
    /// Where the entry's local header and its data start in `out`.
    header_at: usize,
    data_at: usize,
    compressor: Box<CompressorOxide>,
    /// The running CRC-32 of the data so far ([`crc32_update`]).
    crc: u32,
    size: u64,
}

impl DeflateEntry<'_> {
    /// Compresses the next piece of the entry's data into the archive.
    pub fn write(&mut self, data: &[u8]) -> Result<(), ZipError> {
        self.crc = crc32_update(self.crc, data);
        self.size += data.len() as u64;
        if self.size > u64::from(u32::MAX) {
            return Err(ZipError::Unsupported(format!(
                "{}: too large without ZIP64",
                self.name
            )));
        }
        self.deflate(data, TDEFLFlush::None)
    }

    /// Ends the entry: the rest of the compressed data, the CRC and the
    /// sizes in its local header, and its record in the central directory.
    pub fn finish(mut self) -> Result<(), ZipError> {
        self.deflate(&[], TDEFLFlush::Finish)?;
        let too_large = || ZipError::Unsupported(format!("{}: too large without ZIP64", self.name));
        let packed_size = u32::try_from(self.out.len() - self.data_at).map_err(|_| too_large())?;
        let size = u32::try_from(self.size).map_err(|_| too_large())?;
        u32::try_from(self.out.len()).map_err(|_| too_large())?;
        let crc = !self.crc;
        let header = Header::local_of(&self.name, crc, packed_size, size, self.header_at);
        let mut local = Vec::with_capacity(self.data_at - self.header_at);
        header.push(&mut local, false);
        self.out[self.header_at..self.data_at].copy_from_slice(&local);
        if self.central.try_reserve(46 + self.name.len()).is_err() {
            return Err(ZipError::OutOfMemory(self.name.clone()));
        }
        header.push(self.central, true);
        *self.count += 1;
        Ok(())
    }

    /// Runs the compressor over `data`, its output appended to the archive
    /// as far as memory allows.
    fn deflate(&mut self, mut data: &[u8], flush: TDEFLFlush) -> Result<(), ZipError> {
        loop {
            let out = &mut *self.out;
            let mut no_memory = false;
            let (status, used) = compress_to_output(&mut self.compressor, data, flush, |piece| {
                if out.try_reserve(piece.len()).is_err() {
                    no_memory = true;
                    return false;
                }
                out.extend_from_slice(piece);
                true
            });
            if no_memory {
                return Err(ZipError::OutOfMemory(self.name.clone()));
            }
            let rest = data.get(used..).unwrap_or_default();
            match status {
                TDEFLStatus::Done => return Ok(()),
                TDEFLStatus::Okay if rest.is_empty() && flush == TDEFLFlush::None => {
                    return Ok(());
                }
                // More to take, and some taken: on with the rest.
                TDEFLStatus::Okay if rest.len() < data.len() => data = rest,
                // Nothing taken, or an error of the compressor's.
                _ => {
                    return Err(ZipError::Unsupported(format!(
                        "{}: compression failed",
                        self.name
                    )));
                }
            }
        }
    }
}

/// A zip of stored entries (test files).
///
/// # Panics
/// When an entry or the archive does not fit without ZIP64.
pub fn stored_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = Writer::new();
    for (name, data) in files {
        writer
            .add(name, data, Method::Stored)
            .expect("a small test archive");
    }
    writer.finish().expect("a small test archive")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn executable_entries_keep_unix_mode_without_changing_ordinary_metadata() {
        let mut writer = Writer::new();
        writer.add("manifest.json", b"{}", Method::Stored).unwrap();
        writer
            .add_executable("server/launcher", b"native executable", Method::Deflate)
            .unwrap();
        let bytes = writer.finish().unwrap();
        let end = bytes.len() - 22;
        let first = u32_at(&bytes, end + 16).unwrap() as usize;
        assert_eq!(u16_at(&bytes, first + 4), Some(20));
        assert_eq!(u32_at(&bytes, first + 38), Some(0));
        let next = first + 46 + "manifest.json".len();
        assert_eq!(u16_at(&bytes, next + 4), Some(0x0314));
        assert_eq!(u32_at(&bytes, next + 38), Some(0o100755 << 16));
        let archive = Archive::new(bytes).unwrap();
        assert_eq!(archive.read_by_name("manifest.json").unwrap(), b"{}");
        assert_eq!(
            archive.read_by_name("server/launcher").unwrap(),
            b"native executable"
        );
        // The mode as the reader sees it.
        let entry = archive.find("server/launcher").unwrap();
        assert_eq!(entry.unix_mode(), Some(0o100755));
        assert!(!entry.is_special());
        assert_eq!(archive.find("manifest.json").unwrap().unix_mode(), None);
    }

    /// mitcad#5116: an entry written in pieces reads back as their whole,
    /// beside entries added at once, with its CRC and sizes in both
    /// headers; an empty one and one with a UTF-8 name too.
    #[test]
    fn entries_deflated_in_pieces_read_back_whole() {
        let mut whole = Vec::new();
        let mut writer = Writer::new();
        writer.add("first.txt", b"before", Method::Deflate).unwrap();
        let mut entry = writer.deflate_entry("3D/3dmodel.model").unwrap();
        for i in 0..20_000 {
            let line = format!(
                "     <vertex x=\"{i}\" y=\"{}\" z=\"0.5\"/>\n",
                i * 7 % 1000
            );
            entry.write(line.as_bytes()).unwrap();
            whole.extend_from_slice(line.as_bytes());
        }
        entry.finish().unwrap();
        writer.deflate_entry("empty").unwrap().finish().unwrap();
        let mut named = writer.deflate_entry("Ø-π.txt").unwrap();
        named.write(b"a").unwrap();
        named.write(b"").unwrap();
        named.write(b"bc").unwrap();
        named.finish().unwrap();
        writer.add("last.txt", b"after", Method::Stored).unwrap();
        let archive = Archive::new(writer.finish().unwrap()).unwrap();
        assert_eq!(archive.read_by_name("first.txt").unwrap(), b"before");
        assert_eq!(archive.read_by_name("3D/3dmodel.model").unwrap(), whole);
        assert_eq!(archive.read_by_name("empty").unwrap(), b"");
        assert_eq!(archive.read_by_name("Ø-π.txt").unwrap(), b"abc");
        assert_eq!(archive.read_by_name("last.txt").unwrap(), b"after");
        let entry = archive.find("3D/3dmodel.model").unwrap();
        assert_eq!(entry.crc32, crc32(&whole));
        assert_eq!(entry.method, Method::Deflate);
        assert!(entry.compressed_size < entry.size / 4);
        // The local header says what the central directory says.
        let at = archive.data_offset(entry).unwrap() - 30 - entry.name.len();
        let bytes = archive.raw(entry).unwrap().len() as u32;
        let local = &archive.data[at..];
        assert_eq!(u32_at(local, 14), Some(entry.crc32));
        assert_eq!(u32_at(local, 18), Some(bytes));
        assert_eq!(u32_at(local, 22), Some(whole.len() as u32));
    }

    #[test]
    fn symbolic_links_and_special_files_are_told_apart() {
        let mut writer = Writer::new();
        writer.add("plain.txt", b"text", Method::Stored).unwrap();
        writer
            .add_with_unix_mode("link", b"../../outside", Method::Stored, 0o120777)
            .unwrap();
        writer
            .add_with_unix_mode("pipe", b"", Method::Stored, 0o010644)
            .unwrap();
        writer
            .add_with_unix_mode("folder/", b"", Method::Stored, 0o040755)
            .unwrap();
        let archive = Archive::new(writer.finish().unwrap()).unwrap();
        let special = |name: &str| archive.find(name).unwrap().is_special();
        assert!(!special("plain.txt"));
        assert!(special("link"));
        assert!(special("pipe"));
        assert!(!special("folder/"));
    }

    /// Zstandard frames containing RLE blocks, authored here rather than
    /// requiring a compressor or a third-party binary fixture. Unknown-size
    /// frames use a 1 KiB window, so a 16 MiB expansion spans many windows.
    fn zstd_rle_frame(size: usize, known_size: bool) -> Vec<u8> {
        let mut frame = vec![0x28, 0xb5, 0x2f, 0xfd];
        if known_size {
            frame.push(0xa0); // single segment, four-byte content size
            frame.extend_from_slice(&(size as u32).to_le_bytes());
        } else {
            frame.extend_from_slice(&[0, 0]); // no content size, 1 KiB window
        }
        if size == 0 {
            frame.extend_from_slice(&[1, 0, 0]); // final empty raw block
        }
        let mut remaining = size;
        while remaining > 0 {
            let count = remaining.min(if known_size { 128 * 1024 } else { 1024 });
            remaining -= count;
            let header = ((count as u32) << 3) | 2 | u32::from(remaining == 0);
            frame.extend_from_slice(&header.to_le_bytes()[..3]);
            frame.push(7);
        }
        frame
    }

    fn zstd_archive(raw: &[u8], expected: &[u8]) -> Archive {
        let mut archive = Archive::new(stored_zip(&[("x", raw)])).unwrap();
        archive.entries[0].method = Method::Zstd;
        archive.entries[0].size = expected.len() as u64;
        archive.entries[0].crc32 = crc32(expected);
        archive
    }

    #[test]
    fn zstd_output_is_bounded_during_single_frame_decode() {
        for known_size in [false, true] {
            let raw = zstd_rle_frame(16 * 1024 * 1024, known_size);
            let mut out = Vec::new();
            let error = decompress_zstd_into(&raw, 1, &mut out).unwrap_err();
            assert_eq!(error, "more data than the entry size");
            assert_eq!(out.len(), if known_size { 0 } else { 2 });
            assert!(out.capacity() <= 2, "capacity {}", out.capacity());
            let archive = zstd_archive(&raw, &[7]);
            assert!(matches!(
                archive.read_by_name("x"),
                Err(ZipError::Decompress(_))
            ));
        }
    }

    #[test]
    fn zstd_output_budget_is_shared_between_frames() {
        for known_size in [false, true] {
            let mut raw = zstd_rle_frame(3, true);
            raw.extend(zstd_rle_frame(16 * 1024 * 1024, known_size));
            let mut out = Vec::new();
            let error = decompress_zstd_into(&raw, 4, &mut out).unwrap_err();
            assert_eq!(error, "more data than the entry size");
            assert_eq!(out.len(), if known_size { 3 } else { 5 });
            assert!(out.capacity() <= 5, "capacity {}", out.capacity());
        }
    }

    #[test]
    fn zstd_takes_an_encoders_window_larger_than_the_content() {
        // A 2 MiB window (as `.f3d` writers use) over 1000 bytes of content.
        let expected = vec![7u8; 1000];
        let mut raw = zstd_rle_frame(expected.len(), false);
        raw[5] = 0x58;
        assert_eq!(decompress_zstd(&raw, expected.len()).unwrap(), expected);
        assert_eq!(
            zstd_archive(&raw, &expected).read_by_name("x").unwrap(),
            expected
        );
    }

    #[test]
    fn zstd_rejects_excessive_unknown_size_history_before_decoding() {
        // 32 MiB and 2 TiB windows.
        for descriptor in [0x78, 0xf8] {
            let mut raw = zstd_rle_frame(16 * 1024 * 1024, false);
            raw[5] = descriptor;
            let mut out = Vec::new();
            let error = decompress_zstd_into(&raw, 1, &mut out).unwrap_err();
            assert!(error.contains("unsupported history window"), "{error}");
            assert_eq!(out.len(), 0);
            assert_eq!(out.capacity(), 0);
            let archive = zstd_archive(&raw, &[7]);
            assert!(matches!(
                archive.read_by_name("x"),
                Err(ZipError::Decompress(_))
            ));
        }
        // The check uses the remaining cumulative budget, including after a
        // valid frame has used almost all of the entry's declared output.
        let mut raw = zstd_rle_frame(200_000, true);
        let mut next = zstd_rle_frame(1, false);
        next[5] = 0x70; // 16 MiB, above the window always taken
        raw.extend(next);
        let mut out = Vec::new();
        assert!(decompress_zstd_into(&raw, 200_001, &mut out).is_err());
        assert_eq!(out.len(), 200_000);
    }

    #[test]
    fn zstd_valid_frames_exact_boundary_and_empty_entries() {
        for known_size in [false, true] {
            for size in [0, 1, 1024, 16_385] {
                let raw = zstd_rle_frame(size, known_size);
                let expected = vec![7; size];
                assert_eq!(decompress_zstd(&raw, size).unwrap(), expected);
                let archive = zstd_archive(&raw, &expected);
                assert_eq!(archive.read_by_name("x").unwrap(), expected);
            }
        }
        let mut raw = zstd_rle_frame(3, true);
        raw.extend(zstd_rle_frame(0, false));
        raw.extend(zstd_rle_frame(8192, false));
        raw.extend(zstd_rle_frame(0, true));
        let expected = vec![7; 8195];
        let archive = zstd_archive(&raw, &expected);
        assert_eq!(archive.read_by_name("x").unwrap(), expected);
        assert_eq!(decompress_zstd(&[], 0).unwrap(), Vec::<u8>::new());
    }

    #[test]
    fn zstd_keeps_size_crc_and_decode_errors() {
        let raw = zstd_rle_frame(3, true);
        let mut archive = zstd_archive(&raw, &[7; 4]);
        assert!(matches!(
            archive.read_by_name("x"),
            Err(ZipError::Decompress(_))
        ));
        archive.entries[0].size = 3;
        archive.entries[0].crc32 = 0;
        assert!(matches!(
            archive.read_by_name("x"),
            Err(ZipError::Crc { .. })
        ));
        let truncated = &raw[..raw.len() - 1];
        assert!(decompress_zstd(truncated, 3).is_err());
        assert!(decompress_zstd(&[0; 6], 3).is_err());
        let nonempty = zstd_rle_frame(1, false);
        let mut out = Vec::new();
        assert!(decompress_zstd_into(&nonempty, 0, &mut out).is_err());
        assert_eq!(out, [7]);
        assert_eq!(out.capacity(), 1);
    }

    fn build_stored_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        stored_zip(files)
    }

    #[test]
    fn crc_matches_reference_value() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
    }

    #[test]
    fn reads_stored_entries() {
        let zip = build_stored_zip(&[("a.txt", b"hello"), ("dir/b.bin", &[1, 2, 3])]);
        let archive = Archive::new(zip).unwrap();
        assert_eq!(archive.entries().len(), 2);
        assert_eq!(archive.read_by_name("a.txt").unwrap(), b"hello");
        assert_eq!(archive.read_by_name("dir/b.bin").unwrap(), [1, 2, 3]);
        assert_eq!(archive.entries()[0].method, Method::Stored);
        assert!(matches!(
            archive.read_by_name("c"),
            Err(ZipError::NotFound(_))
        ));
    }

    #[test]
    fn rejects_non_zip() {
        assert!(matches!(
            Archive::new(vec![0u8; 100]),
            Err(ZipError::NotZip)
        ));
    }

    #[test]
    fn detects_crc_mismatch() {
        let mut zip = build_stored_zip(&[("a.txt", b"hello")]);
        zip[30 + 5] = b'j'; // first data byte after the 30-byte header and name
        let archive = Archive::new(zip).unwrap();
        assert!(matches!(
            archive.read_by_name("a.txt"),
            Err(ZipError::Crc { .. })
        ));
    }

    #[test]
    fn writes_deflated_entries_and_utf8_names() {
        let text = b"Document Document Document Document".repeat(20);
        let mut writer = Writer::new();
        writer.add("Document.xml", &text, Method::Deflate).unwrap();
        writer
            .add("caf\u{e9}.bin", &[7, 8], Method::Stored)
            .unwrap();
        let archive = Archive::new(writer.finish().unwrap()).unwrap();
        let entry = archive.find("Document.xml").unwrap();
        assert_eq!(entry.method, Method::Deflate);
        assert!(entry.compressed_size < entry.size);
        assert_eq!(archive.read(entry).unwrap(), text);
        assert_eq!(archive.read_by_name("caf\u{e9}.bin").unwrap(), [7, 8]);
        assert!(Writer::new().add("x", b"", Method::Zstd).is_err());
    }

    /// Aligned entries (USDZ packages): each one's data at a multiple of 64
    /// bytes, whatever the names' lengths, padded by an extra field that
    /// other readers skip.
    #[test]
    fn aligns_stored_entries() {
        let mut writer = Writer::new();
        let names = [
            "a.usdc",
            "textures/b.png",
            "c",
            "a-longer-name-of-sixty-bytes-or-so.jpg",
        ];
        for (i, name) in names.iter().enumerate() {
            writer
                .add_aligned(name, &vec![i as u8; 61 + i], 64)
                .unwrap();
        }
        let archive = Archive::new(writer.finish().unwrap()).unwrap();
        for (i, name) in names.iter().enumerate() {
            let entry = archive.find(name).unwrap();
            assert_eq!(entry.method, Method::Stored);
            assert_eq!(archive.data_offset(entry).unwrap() % 64, 0, "{name}");
            assert_eq!(archive.read(entry).unwrap(), vec![i as u8; 61 + i]);
        }
        let first = archive.find("a.usdc").unwrap();
        assert_eq!(archive.data_offset(first).unwrap(), 64);
    }

    /// A one-entry archive whose deflate entry `x` holds `compressed` bytes
    /// that are no valid deflate stream (0xff opens a block of the reserved
    /// type) and declares `size` bytes, in its local header and the central
    /// directory. A read that got past the size checks would fail to
    /// inflate it with `ZipError::Decompress`.
    fn declared_deflate_archive(compressed: usize, size: u32) -> Archive {
        let data = vec![0xffu8; compressed];
        let mut bytes = stored_zip(&[("x", data.as_slice())]);
        let central = u32_at(&bytes, bytes.len() - 22 + 16).unwrap() as usize;
        for (method_at, size_at) in [(8, 22), (central + 10, central + 24)] {
            bytes[method_at..method_at + 2].copy_from_slice(&Method::Deflate.code().to_le_bytes());
            bytes[size_at..size_at + 4].copy_from_slice(&size.to_le_bytes());
        }
        let archive = Archive::new(bytes).unwrap();
        assert_eq!(archive.entries()[0].method, Method::Deflate);
        assert_eq!(archive.entries()[0].size, u64::from(size));
        archive
    }

    #[test]
    fn refuses_an_entry_above_the_default_limit_before_inflating() {
        // 300 MiB declared from 1 MiB (300:1, within the ratio).
        let archive = declared_deflate_archive(1 << 20, 300 << 20);
        let entry = &archive.entries()[0];
        match archive.read(entry) {
            Err(ZipError::Unsupported(what)) => assert!(what.contains("limit"), "{what}"),
            other => panic!("expected the limit to refuse it, got {other:?}"),
        }
        assert!(matches!(
            archive.read_by_name("x"),
            Err(ZipError::Unsupported(_))
        ));
        // The opt-in lets it through to the inflation, which fails on the
        // invalid stream: the limit alone refused it above.
        assert!(matches!(
            archive.read_with_limit(entry, LARGE_ENTRY_LIMIT),
            Err(ZipError::Decompress(_))
        ));
        assert!(matches!(
            archive.read_by_name_with_limit("x", 512 << 20),
            Err(ZipError::Decompress(_))
        ));
        // A limit above the largest one is the largest one.
        assert!(matches!(
            archive.read_with_limit(entry, u64::MAX),
            Err(ZipError::Decompress(_))
        ));
        assert!(matches!(
            archive.read_with_limit(entry, 299 << 20),
            Err(ZipError::Unsupported(_))
        ));
    }

    #[test]
    fn refuses_an_entry_expanding_more_than_deflate_can() {
        // 100 MiB declared from 10 KiB (10240:1), below the default limit.
        let archive = declared_deflate_archive(10 << 10, 100 << 20);
        let entry = &archive.entries()[0];
        for result in [
            archive.read(entry),
            archive.read_with_limit(entry, LARGE_ENTRY_LIMIT),
        ] {
            match result {
                Err(ZipError::Corrupt(what)) => assert!(what.contains("1032:1"), "{what}"),
                other => panic!("expected the ratio check to refuse it, got {other:?}"),
            }
        }
        // 100:1 passes the checks (and fails to inflate the invalid stream).
        let archive = declared_deflate_archive(1 << 20, 100 << 20);
        assert!(matches!(
            archive.read_by_name("x"),
            Err(ZipError::Decompress(_))
        ));
        // A Zstandard run of equal bytes: 4 MiB from about 140 bytes.
        let expected = vec![7u8; 4 << 20];
        let archive = zstd_archive(&zstd_rle_frame(expected.len(), true), &expected);
        assert!(matches!(
            archive.read_by_name("x"),
            Err(ZipError::Corrupt(_))
        ));
    }

    #[test]
    fn reads_deflate_entries_at_deflates_best_ratio() {
        // Zeros deflate at close to the ceiling; above the check's floor.
        let zeros = vec![0u8; 3 << 20];
        let mut writer = Writer::new();
        writer.add("zeros", &zeros, Method::Deflate).unwrap();
        let archive = Archive::new(writer.finish().unwrap()).unwrap();
        let entry = archive.find("zeros").unwrap();
        assert!(entry.size / entry.compressed_size > 100, "{entry:?}");
        assert_eq!(archive.read(entry).unwrap(), zeros);
    }

    #[test]
    fn inflates_deflate_data() {
        // Round trip through miniz_oxide's own raw deflate compressor.
        let text = b"hello hello hello";
        let compressed = miniz_oxide::deflate::compress_to_vec(text, 6);
        let back =
            miniz_oxide::inflate::decompress_to_vec_with_limit(&compressed, text.len()).unwrap();
        assert_eq!(back, text);
    }
}
