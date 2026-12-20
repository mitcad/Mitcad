// SPDX-License-Identifier: MIT
//! The objects of a PDF file (mitcad#5219), for the PDF underlays: MitCad's
//! own reader of the format's published structure, written anew (no code
//! of another reader taken). It reads the cross-reference tables and
//! streams of each revision (newest first, through `/Prev`), objects
//! packed in object streams, and the stream filters a drawing's pages use
//! (Flate with its PNG predictors, ASCII hex and ASCII base-85). A file
//! whose cross-references do not read is read by finding its objects
//! (`n g obj`) in order. Encrypted files are refused in words.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};

/// The most bytes a stream is inflated to.
const MAX_STREAM: usize = 256 << 20;

/// How deep references and arrays are followed.
const MAX_DEPTH: usize = 32;

/// A PDF object. Every value is kept as read, also those the underlays
/// do not use (a boolean, a reference's generation).
#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Obj {
    Null,
    Bool(bool),
    Num(f64),
    Str(Vec<u8>),
    Name(String),
    Array(Vec<Obj>),
    Dict(Dict),
    /// An indirect reference: object number and generation.
    Ref(u32, u16),
    /// A stream: its dictionary and its bytes as the file has them
    /// (filters not undone).
    Stream(Dict, Vec<u8>),
}

/// A dictionary by key (without the slash).
pub(crate) type Dict = BTreeMap<String, Obj>;

impl Obj {
    pub(crate) fn num(&self) -> Option<f64> {
        match self {
            Obj::Num(v) => Some(*v),
            _ => None,
        }
    }

    pub(crate) fn name(&self) -> Option<&str> {
        match self {
            Obj::Name(n) => Some(n),
            _ => None,
        }
    }

    pub(crate) fn dict(&self) -> Option<&Dict> {
        match self {
            Obj::Dict(d) | Obj::Stream(d, _) => Some(d),
            _ => None,
        }
    }

    pub(crate) fn array(&self) -> Option<&[Obj]> {
        match self {
            Obj::Array(a) => Some(a),
            _ => None,
        }
    }

    pub(crate) fn string(&self) -> Option<&[u8]> {
        match self {
            Obj::Str(s) => Some(s),
            _ => None,
        }
    }
}

// --- Tokens -----------------------------------------------------------------------

/// A token of PDF's syntax.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Tok {
    /// A number, and whether it was written as an integer.
    Num(f64, bool),
    Str(Vec<u8>),
    Name(String),
    ArrOpen,
    ArrClose,
    DictOpen,
    DictClose,
    /// A keyword or an operator.
    Word(Vec<u8>),
}

pub(crate) fn is_white(b: u8) -> bool {
    matches!(b, 0 | 9 | 10 | 12 | 13 | 32)
}

fn is_delim(b: u8) -> bool {
    matches!(
        b,
        b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%'
    )
}

fn hex_value(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Reads tokens from bytes.
#[derive(Clone)]
pub(crate) struct Lexer<'a> {
    pub(crate) data: &'a [u8],
    pub(crate) pos: usize,
}

impl<'a> Lexer<'a> {
    pub(crate) fn new(data: &'a [u8], pos: usize) -> Lexer<'a> {
        Lexer { data, pos }
    }

    fn peek(&self) -> Option<u8> {
        self.data.get(self.pos).copied()
    }

    /// Passes over white space and comments.
    pub(crate) fn skip_white(&mut self) {
        while let Some(b) = self.peek() {
            if is_white(b) {
                self.pos += 1;
            } else if b == b'%' {
                while let Some(c) = self.peek() {
                    if c == b'\n' || c == b'\r' {
                        break;
                    }
                    self.pos += 1;
                }
            } else {
                break;
            }
        }
    }

    /// The next token; None at the end.
    pub(crate) fn token(&mut self) -> Option<Tok> {
        self.skip_white();
        let b = self.peek()?;
        self.pos += 1;
        Some(match b {
            b'[' => Tok::ArrOpen,
            b']' => Tok::ArrClose,
            b'{' | b'}' => Tok::Word(vec![b]),
            b'<' => {
                if self.peek() == Some(b'<') {
                    self.pos += 1;
                    Tok::DictOpen
                } else {
                    Tok::Str(self.hex_string())
                }
            }
            b'>' => {
                if self.peek() == Some(b'>') {
                    self.pos += 1;
                    Tok::DictClose
                } else {
                    Tok::Word(vec![b'>'])
                }
            }
            b'(' => Tok::Str(self.literal_string()),
            b'/' => Tok::Name(self.name()),
            b'0'..=b'9' | b'+' | b'-' | b'.' => {
                let start = self.pos - 1;
                while let Some(c) = self.peek() {
                    if c.is_ascii_digit() || c == b'.' || c == b'+' || c == b'-' {
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                let text = &self.data[start..self.pos];
                let int = !text.contains(&b'.');
                match std::str::from_utf8(text)
                    .ok()
                    .and_then(|t| t.parse::<f64>().ok())
                {
                    Some(v) => Tok::Num(v, int),
                    // `-` alone or `1-2`: a malformed number reads as 0.
                    None => Tok::Num(0.0, int),
                }
            }
            _ => {
                let start = self.pos - 1;
                while let Some(c) = self.peek() {
                    if is_white(c) || is_delim(c) {
                        break;
                    }
                    self.pos += 1;
                }
                Tok::Word(self.data[start..self.pos].to_vec())
            }
        })
    }

    fn hex_string(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut high: Option<u8> = None;
        while let Some(c) = self.peek() {
            self.pos += 1;
            if c == b'>' {
                break;
            }
            let Some(v) = hex_value(c) else {
                continue;
            };
            match high.take() {
                Some(h) => out.push(h << 4 | v),
                None => high = Some(v),
            }
        }
        if let Some(h) = high {
            out.push(h << 4);
        }
        out
    }

    fn literal_string(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut depth = 1usize;
        while let Some(c) = self.peek() {
            self.pos += 1;
            match c {
                b'(' => {
                    depth += 1;
                    out.push(c);
                }
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                    out.push(c);
                }
                b'\\' => {
                    let Some(e) = self.peek() else {
                        break;
                    };
                    self.pos += 1;
                    match e {
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'\r' => {
                            if self.peek() == Some(b'\n') {
                                self.pos += 1;
                            }
                        }
                        b'\n' => {}
                        b'0'..=b'7' => {
                            let mut v = u32::from(e - b'0');
                            for _ in 0..2 {
                                match self.peek() {
                                    Some(d @ b'0'..=b'7') => {
                                        self.pos += 1;
                                        v = v * 8 + u32::from(d - b'0');
                                    }
                                    _ => break,
                                }
                            }
                            out.push((v & 0xff) as u8);
                        }
                        other => out.push(other),
                    }
                }
                _ => out.push(c),
            }
        }
        out
    }

    fn name(&mut self) -> String {
        let mut out = Vec::new();
        while let Some(c) = self.peek() {
            if is_white(c) || is_delim(c) {
                break;
            }
            self.pos += 1;
            if c == b'#'
                && let (Some(h), Some(l)) = (
                    self.data.get(self.pos).copied().and_then(hex_value),
                    self.data.get(self.pos + 1).copied().and_then(hex_value),
                )
            {
                self.pos += 2;
                out.push(h << 4 | l);
                continue;
            }
            out.push(c);
        }
        String::from_utf8_lossy(&out).into_owned()
    }

    /// An object from the next tokens: a reference `n g R` from its
    /// numbers, arrays and dictionaries with what they hold; None at the
    /// end or at a token that starts no object (an operator, a closing
    /// bracket).
    pub(crate) fn object(&mut self) -> Option<Obj> {
        self.object_at(0)
    }

    fn object_at(&mut self, depth: usize) -> Option<Obj> {
        if depth > MAX_DEPTH {
            return None;
        }
        let tok = self.token()?;
        Some(match tok {
            Tok::Num(v, true) => {
                let back = self.pos;
                if v >= 0.0
                    && let Some(Tok::Num(g, true)) = self.token()
                    && g >= 0.0
                    && self.token() == Some(Tok::Word(b"R".to_vec()))
                {
                    return Some(Obj::Ref(v as u32, g as u16));
                }
                self.pos = back;
                Obj::Num(v)
            }
            Tok::Num(v, false) => Obj::Num(v),
            Tok::Str(s) => Obj::Str(s),
            Tok::Name(n) => Obj::Name(n),
            Tok::ArrOpen => {
                let mut items = Vec::new();
                loop {
                    self.skip_white();
                    match self.peek() {
                        None => break,
                        Some(b']') => {
                            self.pos += 1;
                            break;
                        }
                        _ => {}
                    }
                    let before = self.pos;
                    match self.object_at(depth + 1) {
                        Some(o) => items.push(o),
                        None if self.pos == before => break,
                        None => {}
                    }
                }
                Obj::Array(items)
            }
            Tok::DictOpen => {
                let mut dict = Dict::new();
                loop {
                    match self.token() {
                        None | Some(Tok::DictClose) => break,
                        Some(Tok::Name(key)) => {
                            let value = self.object_at(depth + 1).unwrap_or(Obj::Null);
                            dict.insert(key, value);
                        }
                        Some(_) => {}
                    }
                }
                Obj::Dict(dict)
            }
            Tok::Word(w) => match w.as_slice() {
                b"true" => Obj::Bool(true),
                b"false" => Obj::Bool(false),
                b"null" => Obj::Null,
                _ => {
                    self.pos -= w.len();
                    return None;
                }
            },
            Tok::ArrClose | Tok::DictClose => return None,
        })
    }
}

// --- Filters ----------------------------------------------------------------------

/// Inflates a zlib stream; a damaged one gives what came before the
/// damage.
fn inflate(raw: &[u8]) -> Result<Vec<u8>, String> {
    match miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(raw, MAX_STREAM) {
        Ok(out) => Ok(out),
        Err(e) if !e.output.is_empty() => Ok(e.output),
        Err(_) => match miniz_oxide::inflate::decompress_to_vec_with_limit(raw, MAX_STREAM) {
            Ok(out) => Ok(out),
            Err(e) if !e.output.is_empty() => Ok(e.output),
            Err(_) => Err("a compressed stream of the file is damaged".to_string()),
        },
    }
}

/// Undoes the PNG predictors of a Flate stream (`/Predictor` 10 to 15).
fn unpredict(data: Vec<u8>, parms: Option<&Dict>) -> Vec<u8> {
    let get = |key: &str, default: f64| {
        parms
            .and_then(|p| p.get(key))
            .and_then(Obj::num)
            .unwrap_or(default)
    };
    let predictor = get("Predictor", 1.0) as i64;
    let colors = get("Colors", 1.0).max(1.0) as usize;
    let bits = get("BitsPerComponent", 8.0).max(1.0) as usize;
    let columns = get("Columns", 1.0).max(1.0) as usize;
    if predictor == 2 && bits == 8 {
        // The TIFF predictor (mitcad#5319): each sample the difference
        // from the one left of it, row by row.
        let row = colors * columns;
        let mut out = data;
        for line in out.chunks_mut(row.max(1)) {
            for i in colors..line.len() {
                line[i] = line[i].wrapping_add(line[i - colors]);
            }
        }
        return out;
    }
    if predictor < 10 {
        return data;
    }
    let bpp = (colors * bits).div_ceil(8).max(1);
    let row = (colors * bits * columns).div_ceil(8);
    let mut out = Vec::with_capacity(data.len());
    let mut prev = vec![0u8; row];
    for chunk in data.chunks(row + 1) {
        if chunk.len() < 2 {
            break;
        }
        let kind = chunk[0];
        let mut cur: Vec<u8> = chunk[1..].to_vec();
        cur.resize(row, 0);
        for i in 0..row {
            let left = if i >= bpp { cur[i - bpp] } else { 0 };
            let up = prev[i];
            let up_left = if i >= bpp { prev[i - bpp] } else { 0 };
            let add = match kind {
                1 => left,
                2 => up,
                3 => ((u16::from(left) + u16::from(up)) / 2) as u8,
                4 => {
                    let p = i16::from(left) + i16::from(up) - i16::from(up_left);
                    let pa = (p - i16::from(left)).abs();
                    let pb = (p - i16::from(up)).abs();
                    let pc = (p - i16::from(up_left)).abs();
                    if pa <= pb && pa <= pc {
                        left
                    } else if pb <= pc {
                        up
                    } else {
                        up_left
                    }
                }
                _ => 0,
            };
            cur[i] = cur[i].wrapping_add(add);
        }
        out.extend_from_slice(&cur);
        prev = cur;
    }
    out
}

fn ascii_hex(raw: &[u8]) -> Vec<u8> {
    let mut lex = Lexer::new(raw, 0);
    lex.hex_string()
}

fn ascii85(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut group: Vec<u32> = Vec::with_capacity(5);
    let flush = |group: &mut Vec<u32>, out: &mut Vec<u8>| {
        if group.is_empty() {
            return;
        }
        let n = group.len();
        while group.len() < 5 {
            group.push(84);
        }
        let v = group.iter().fold(0u64, |acc, d| acc * 85 + u64::from(*d)) as u32;
        let bytes = v.to_be_bytes();
        out.extend_from_slice(&bytes[..n - 1]);
        group.clear();
    };
    let mut i = 0;
    // An opening `<~` is passed over.
    if raw.starts_with(b"<~") {
        i = 2;
    }
    while i < raw.len() {
        let c = raw[i];
        i += 1;
        match c {
            b'~' => break,
            b'z' if group.is_empty() => out.extend_from_slice(&[0, 0, 0, 0]),
            b'!'..=b'u' => {
                group.push(u32::from(c - b'!'));
                if group.len() == 5 {
                    flush(&mut group, &mut out);
                }
            }
            _ => {}
        }
    }
    flush(&mut group, &mut out);
    out
}

/// Undoes LZW compression (mitcad#5319): codes of 9 to 12 bits, 256
/// clears the table, 257 ends; `early` codes grow one code before the
/// table is full (`/EarlyChange`, 1 by default).
fn lzw(raw: &[u8], early: bool) -> Vec<u8> {
    let mut out = Vec::new();
    let mut table: Vec<Vec<u8>> = Vec::new();
    let reset = |table: &mut Vec<Vec<u8>>| {
        table.clear();
        table.extend((0..=255u8).map(|b| vec![b]));
        // 256 and 257: the clear and end codes.
        table.push(Vec::new());
        table.push(Vec::new());
    };
    reset(&mut table);
    let mut width = 9u32;
    let (mut acc, mut have) = (0u32, 0u32);
    let mut prev: Option<Vec<u8>> = None;
    let mut bytes = raw.iter();
    loop {
        while have < width {
            let Some(b) = bytes.next() else {
                return out;
            };
            acc = (acc << 8) | u32::from(*b);
            have += 8;
        }
        let code = ((acc >> (have - width)) & ((1 << width) - 1)) as usize;
        have -= width;
        acc &= (1u32 << have).wrapping_sub(1);
        if code == 256 {
            reset(&mut table);
            width = 9;
            prev = None;
            continue;
        }
        if code == 257 {
            break;
        }
        let entry = if code < table.len() {
            table[code].clone()
        } else if let Some(p) = &prev {
            let mut e = p.clone();
            e.push(p[0]);
            e
        } else {
            break;
        };
        out.extend_from_slice(&entry);
        if out.len() > MAX_STREAM {
            break;
        }
        if let Some(p) = prev.take()
            && table.len() < 4096
        {
            let mut grown = p;
            grown.push(entry[0]);
            table.push(grown);
        }
        prev = Some(entry);
        let next = table.len() + usize::from(early);
        width = match next {
            n if n >= 2048 => 12,
            n if n >= 1024 => 11,
            n if n >= 512 => 10,
            _ => 9,
        };
    }
    out
}

/// Undoes run-length compression (mitcad#5319): a length byte below 128
/// copies that many plus one bytes, above 128 repeats the next byte 257
/// less it times, 128 ends.
fn run_length(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < raw.len() {
        let n = raw[i] as usize;
        i += 1;
        match n {
            0..=127 => {
                let end = (i + n + 1).min(raw.len());
                out.extend_from_slice(&raw[i..end]);
                i = end;
            }
            128 => break,
            _ => {
                if let Some(b) = raw.get(i) {
                    out.extend(std::iter::repeat_n(*b, 257 - n));
                }
                i += 1;
            }
        }
        if out.len() > MAX_STREAM {
            break;
        }
    }
    out
}

/// The filters an image's data is compressed with that MitCad does not
/// undo as a stream's: the image's own codings.
pub(crate) fn is_image_filter(name: &str) -> bool {
    matches!(
        name,
        "DCTDecode" | "DCT" | "JPXDecode" | "CCITTFaxDecode" | "CCF" | "JBIG2Decode"
    )
}

// --- The file ---------------------------------------------------------------------

/// Where an object is.
#[derive(Clone, Copy, Debug)]
enum Loc {
    /// At this byte of the file.
    At(usize),
    /// The `index`th object of an object stream.
    Packed { stream: u32, index: u32 },
}

/// A classic cross-reference table's entries from `at` (after `xref`)
/// and its trailer.
fn xref_table(data: &[u8], at: usize) -> Result<(Vec<(u32, Loc)>, Dict), String> {
    let mut lex = Lexer::new(data, at);
    let mut entries = Vec::new();
    loop {
        match lex.token() {
            Some(Tok::Num(start, true)) => {
                let Some(Tok::Num(count, true)) = lex.token() else {
                    return Err("a cross-reference table does not read".to_string());
                };
                for i in 0..count.max(0.0) as u32 {
                    let (Some(Tok::Num(offset, _)), Some(Tok::Num(_, _)), Some(Tok::Word(kind))) =
                        (lex.token(), lex.token(), lex.token())
                    else {
                        return Err("a cross-reference entry does not read".to_string());
                    };
                    if kind == b"n" && offset > 0.0 {
                        entries.push((start as u32 + i, Loc::At(offset as usize)));
                    }
                }
            }
            Some(Tok::Word(w)) if w == b"trailer" => {
                return match lex.object() {
                    Some(Obj::Dict(d)) => Ok((entries, d)),
                    _ => Err("a trailer does not read".to_string()),
                };
            }
            _ => return Err("a cross-reference table has no trailer".to_string()),
        }
    }
}

/// An object stream decoded: each object's number and its bytes' start,
/// and the decoded bytes.
type PackedStream = (Vec<(u32, usize)>, Vec<u8>);

/// A PDF file's objects.
pub(crate) struct PdfFile {
    data: Vec<u8>,
    xref: HashMap<u32, Loc>,
    pub(crate) trailer: Dict,
    /// Object streams decoded: each object's number and its bytes' start,
    /// and the decoded bytes.
    packed: RefCell<HashMap<u32, PackedStream>>,
}

impl PdfFile {
    /// Reads a file's cross-references; refused in words for what is no
    /// PDF file or an encrypted one.
    pub(crate) fn parse(data: Vec<u8>) -> Result<PdfFile, String> {
        let head = &data[..data.len().min(1024)];
        if !head.windows(5).any(|w| w == b"%PDF-") {
            return Err("The file is no PDF file.".to_string());
        }
        let mut file = PdfFile {
            data,
            xref: HashMap::new(),
            trailer: Dict::new(),
            packed: RefCell::new(HashMap::new()),
        };
        let read = file.read_xref();
        let has_root = file.trailer.contains_key("Root");
        if read.is_err() || !has_root || file.xref.is_empty() {
            file.rebuild();
        }
        if !file.trailer.contains_key("Root") {
            return Err("The PDF file's pages could not be found: it is damaged.".to_string());
        }
        if file.trailer.contains_key("Encrypt") {
            return Err("The PDF file is encrypted: MitCad reads only open PDF files.".to_string());
        }
        Ok(file)
    }

    /// The offset `startxref` names.
    fn start_xref(&self) -> Option<usize> {
        let tail = self.data.len().saturating_sub(4096);
        let at = self.data[tail..]
            .windows(9)
            .rposition(|w| w == b"startxref")?
            + tail
            + 9;
        let mut lex = Lexer::new(&self.data, at);
        match lex.token()? {
            Tok::Num(v, true) if v >= 0.0 => Some(v as usize),
            _ => None,
        }
    }

    fn read_xref(&mut self) -> Result<(), String> {
        let mut next = self.start_xref();
        let mut seen: HashSet<usize> = HashSet::new();
        while let Some(off) = next.take() {
            if off >= self.data.len() || !seen.insert(off) {
                break;
            }
            let pos = {
                let mut lex = Lexer::new(&self.data, off);
                lex.skip_white();
                lex.pos
            };
            let trailer = if self.data[pos..].starts_with(b"xref") {
                let (entries, trailer) = xref_table(&self.data, pos + 4)?;
                for (num, loc) in entries {
                    self.xref.entry(num).or_insert(loc);
                }
                if let Some(stm) = trailer
                    .get("XRefStm")
                    .and_then(Obj::num)
                    .filter(|v| *v >= 0.0)
                {
                    // A hybrid file's stream of the objects packed.
                    let _ = self.xref_stream(stm as usize);
                }
                trailer
            } else {
                self.xref_stream(pos)?
            };
            next = trailer
                .get("Prev")
                .and_then(Obj::num)
                .filter(|v| *v >= 0.0)
                .map(|v| v as usize);
            if self.trailer.is_empty() {
                self.trailer = trailer;
            } else {
                for (k, v) in trailer {
                    self.trailer.entry(k).or_insert(v);
                }
            }
        }
        Ok(())
    }

    /// A cross-reference stream's entries (the newer ones kept); its
    /// dictionary is the trailer.
    fn xref_stream(&mut self, off: usize) -> Result<Dict, String> {
        let Some((_, obj)) = self.object_at(off) else {
            return Err("a cross-reference stream does not read".to_string());
        };
        let Obj::Stream(dict, raw) = obj else {
            return Err("a cross-reference stream does not read".to_string());
        };
        let data = self.decode(&dict, &raw)?;
        let widths: Vec<usize> = dict
            .get("W")
            .and_then(Obj::array)
            .map(|a| {
                a.iter()
                    .map(|o| o.num().unwrap_or(0.0).max(0.0) as usize)
                    .collect()
            })
            .unwrap_or_default();
        if widths.len() < 3 || widths.iter().any(|w| *w > 8) {
            return Err("a cross-reference stream has no widths".to_string());
        }
        let size = dict.get("Size").and_then(Obj::num).unwrap_or(0.0) as u32;
        let index: Vec<u32> = dict
            .get("Index")
            .and_then(Obj::array)
            .map(|a| a.iter().map(|o| o.num().unwrap_or(0.0) as u32).collect())
            .unwrap_or_else(|| vec![0, size]);
        let entry = widths[0] + widths[1] + widths[2];
        if entry == 0 {
            return Err("a cross-reference stream has no widths".to_string());
        }
        let field = |bytes: &[u8]| bytes.iter().fold(0u64, |acc, b| acc << 8 | u64::from(*b));
        let mut at = 0usize;
        for pair in index.chunks(2) {
            let [start, count] = [pair[0], pair.get(1).copied().unwrap_or(0)];
            for i in 0..count {
                let Some(bytes) = data.get(at..at + entry) else {
                    break;
                };
                at += entry;
                let kind = if widths[0] == 0 {
                    1
                } else {
                    field(&bytes[..widths[0]])
                };
                let b = field(&bytes[widths[0]..widths[0] + widths[1]]);
                let c = field(&bytes[widths[0] + widths[1]..]);
                let num = start + i;
                let loc = match kind {
                    1 => Loc::At(b as usize),
                    2 => Loc::Packed {
                        stream: b as u32,
                        index: c as u32,
                    },
                    _ => continue,
                };
                self.xref.entry(num).or_insert(loc);
            }
        }
        Ok(dict)
    }

    /// Finds the objects by their `n g obj` heads (the later of a number
    /// kept) and the trailer, for a file whose cross-references do not
    /// read.
    fn rebuild(&mut self) {
        let mut found: Vec<(u32, usize)> = Vec::new();
        let data = &self.data;
        let mut i = 0;
        while let Some(rel) = data[i..].windows(3).position(|w| w == b"obj") {
            let at = i + rel;
            i = at + 3;
            if at == 0 || !is_white(data[at - 1]) {
                continue;
            }
            if data.get(at + 3).is_some_and(u8::is_ascii_alphabetic) {
                continue;
            }
            // Back over the generation and the number.
            let mut j = at;
            let mut numbers = Vec::new();
            for _ in 0..2 {
                while j > 0 && is_white(data[j - 1]) {
                    j -= 1;
                }
                let end = j;
                while j > 0 && data[j - 1].is_ascii_digit() {
                    j -= 1;
                }
                if j == end {
                    break;
                }
                numbers.push(&data[j..end]);
            }
            if numbers.len() == 2
                && let Some(num) = std::str::from_utf8(numbers[1])
                    .ok()
                    .and_then(|t| t.parse::<u32>().ok())
            {
                found.push((num, j));
            }
        }
        self.xref.clear();
        for (num, at) in found {
            self.xref.insert(num, Loc::At(at));
        }
        // The objects packed in object streams.
        let streams: Vec<u32> = self.xref.keys().copied().collect();
        for s in streams {
            let Some(Obj::Stream(dict, _)) = self.get(s) else {
                continue;
            };
            match dict.get("Type").and_then(Obj::name) {
                Some("ObjStm") => {
                    let n = dict.get("N").and_then(Obj::num).unwrap_or(0.0) as u32;
                    if let Some((entries, _)) = self.packed_stream(s) {
                        for (index, (num, _)) in entries.iter().enumerate().take(n as usize) {
                            self.xref.entry(*num).or_insert(Loc::Packed {
                                stream: s,
                                index: index as u32,
                            });
                        }
                    }
                }
                Some("XRef") if self.trailer.is_empty() => {
                    self.trailer = dict.clone();
                }
                _ => {}
            }
        }
        if let Some(at) = self.data.windows(7).rposition(|w| w == b"trailer") {
            let mut lex = Lexer::new(&self.data, at + 7);
            if let Some(Obj::Dict(d)) = lex.object() {
                for (k, v) in d {
                    self.trailer.insert(k, v);
                }
            }
        }
        if !self.trailer.contains_key("Root") {
            let nums: Vec<u32> = self.xref.keys().copied().collect();
            for n in nums {
                let is_catalog = self.get(n).is_some_and(|o| {
                    o.dict().and_then(|d| d.get("Type")).and_then(Obj::name) == Some("Catalog")
                });
                if is_catalog {
                    self.trailer.insert("Root".to_string(), Obj::Ref(n, 0));
                    break;
                }
            }
        }
        self.trailer.remove("Prev");
    }

    /// The object whose head is at `off`: its number and the object (a
    /// stream with its bytes).
    fn object_at(&self, off: usize) -> Option<(u32, Obj)> {
        let mut lex = Lexer::new(&self.data, off);
        let Tok::Num(num, true) = lex.token()? else {
            return None;
        };
        let Tok::Num(_, true) = lex.token()? else {
            return None;
        };
        if lex.token()? != Tok::Word(b"obj".to_vec()) {
            return None;
        }
        let obj = lex.object()?;
        let Obj::Dict(dict) = obj else {
            return Some((num as u32, obj));
        };
        if lex.token() != Some(Tok::Word(b"stream".to_vec())) {
            return Some((num as u32, Obj::Dict(dict)));
        }
        let mut start = lex.pos;
        if self.data.get(start) == Some(&b'\r') {
            start += 1;
        }
        if self.data.get(start) == Some(&b'\n') {
            start += 1;
        }
        let length = match dict.get("Length") {
            Some(Obj::Num(v)) => Some(*v),
            Some(Obj::Ref(n, _)) if *n != num as u32 => self.get_plain(*n).and_then(|o| o.num()),
            _ => None,
        }
        .filter(|v| *v >= 0.0)
        .map(|v| v as usize);
        let fits = length.filter(|len| {
            let end = start + len;
            end <= self.data.len() && {
                let mut after = Lexer::new(&self.data, end);
                after.skip_white();
                self.data[after.pos..].starts_with(b"endstream")
            }
        });
        let end = match fits {
            Some(len) => start + len,
            None => {
                let rel = self.data[start..]
                    .windows(9)
                    .position(|w| w == b"endstream")?;
                let mut end = start + rel;
                if end > start && self.data[end - 1] == b'\n' {
                    end -= 1;
                }
                if end > start && self.data[end - 1] == b'\r' {
                    end -= 1;
                }
                end
            }
        };
        Some((
            num as u32,
            Obj::Stream(dict, self.data[start..end].to_vec()),
        ))
    }

    /// An object that is no stream, read without following its length (a
    /// stream's `/Length` named by reference).
    fn get_plain(&self, num: u32) -> Option<Obj> {
        match self.xref.get(&num)? {
            Loc::At(off) => {
                let mut lex = Lexer::new(&self.data, *off);
                lex.token()?;
                lex.token()?;
                lex.token()?;
                lex.object()
            }
            Loc::Packed { .. } => self.get(num),
        }
    }

    /// An object stream's entries and its decoded bytes.
    fn packed_stream(&self, stream: u32) -> Option<PackedStream> {
        if let Some(found) = self.packed.borrow().get(&stream) {
            return Some(found.clone());
        }
        let Loc::At(off) = *self.xref.get(&stream)? else {
            return None;
        };
        let (_, Obj::Stream(dict, raw)) = self.object_at(off)? else {
            return None;
        };
        let data = self.decode(&dict, &raw).ok()?;
        let n = dict.get("N").and_then(Obj::num).unwrap_or(0.0) as usize;
        let first = dict.get("First").and_then(Obj::num).unwrap_or(0.0) as usize;
        let mut lex = Lexer::new(&data, 0);
        let mut entries = Vec::with_capacity(n);
        for _ in 0..n {
            let (Some(Tok::Num(num, _)), Some(Tok::Num(at, _))) = (lex.token(), lex.token()) else {
                break;
            };
            entries.push((num as u32, first + at as usize));
        }
        let found = (entries, data);
        self.packed.borrow_mut().insert(stream, found.clone());
        Some(found)
    }

    /// An object by its number; None when the file has none.
    pub(crate) fn get(&self, num: u32) -> Option<Obj> {
        match *self.xref.get(&num)? {
            Loc::At(off) => self.object_at(off).map(|(_, o)| o),
            Loc::Packed { stream, index } => {
                let (entries, data) = self.packed_stream(stream)?;
                let (_, at) = entries
                    .get(index as usize)
                    .copied()
                    .or_else(|| entries.iter().find(|(n, _)| *n == num).copied())?;
                Lexer::new(&data, at).object()
            }
        }
    }

    /// An object with a reference followed (several in turn); Null for a
    /// reference to nothing.
    pub(crate) fn resolve(&self, o: &Obj) -> Obj {
        let mut cur = o.clone();
        for _ in 0..MAX_DEPTH {
            match cur {
                Obj::Ref(n, _) => cur = self.get(n).unwrap_or(Obj::Null),
                other => return other,
            }
        }
        Obj::Null
    }

    /// A dictionary's entry, its reference followed.
    pub(crate) fn entry(&self, d: &Dict, key: &str) -> Obj {
        d.get(key).map_or(Obj::Null, |o| self.resolve(o))
    }

    /// A stream's bytes with its filters undone; refused in words for a
    /// filter MitCad does not undo (an image's).
    pub(crate) fn decode(&self, dict: &Dict, raw: &[u8]) -> Result<Vec<u8>, String> {
        match self.decode_image(dict, raw)? {
            (data, None) => Ok(data),
            (_, Some((other, _))) => Err(format!("a stream is compressed as {other}")),
        }
    }

    /// A stream's bytes with its filters undone up to an image's own
    /// coding (mitcad#5319), which is returned with its parameters for the
    /// image's reader: a JPEG's bytes, a fax image's.
    #[allow(clippy::type_complexity)]
    pub(crate) fn decode_image(
        &self,
        dict: &Dict,
        raw: &[u8],
    ) -> Result<(Vec<u8>, Option<(String, Option<Dict>)>), String> {
        let filters: Vec<String> = match self.entry(dict, "Filter") {
            Obj::Name(n) => vec![n],
            Obj::Array(a) => a
                .iter()
                .filter_map(|o| self.resolve(o).name().map(str::to_string))
                .collect(),
            _ => Vec::new(),
        };
        let parms: Vec<Option<Dict>> = match self.entry(dict, "DecodeParms") {
            Obj::Dict(d) => vec![Some(d)],
            Obj::Array(a) => a.iter().map(|o| self.resolve(o).dict().cloned()).collect(),
            _ => Vec::new(),
        };
        let mut data = raw.to_vec();
        for (i, f) in filters.iter().enumerate() {
            let parm = parms.get(i).and_then(Option::as_ref);
            data = match f.as_str() {
                "FlateDecode" | "Fl" => unpredict(inflate(&data)?, parm),
                "ASCIIHexDecode" | "AHx" => ascii_hex(&data),
                "ASCII85Decode" | "A85" => ascii85(&data),
                "LZWDecode" | "LZW" => {
                    let early = parm
                        .and_then(|p| p.get("EarlyChange"))
                        .and_then(Obj::num)
                        .is_none_or(|v| v != 0.0);
                    unpredict(lzw(&data, early), parm)
                }
                "RunLengthDecode" | "RL" => run_length(&data),
                other if is_image_filter(other) && i + 1 == filters.len() => {
                    return Ok((data, Some((other.to_string(), parm.cloned()))));
                }
                other => return Err(format!("a stream is compressed as {other}")),
            };
        }
        Ok((data, None))
    }

    /// The bytes of a stream object (or of each stream of an array, one
    /// after the other, as a page's contents are).
    pub(crate) fn stream_bytes(&self, o: &Obj) -> Vec<u8> {
        match self.resolve(o) {
            Obj::Stream(d, raw) => self.decode(&d, &raw).unwrap_or_default(),
            Obj::Array(items) => {
                let mut out = Vec::new();
                for item in &items {
                    if let Obj::Stream(d, raw) = self.resolve(item)
                        && let Ok(bytes) = self.decode(&d, &raw)
                    {
                        out.extend_from_slice(&bytes);
                        out.push(b'\n');
                    }
                }
                out
            }
            _ => Vec::new(),
        }
    }
}

/// A text string's characters: UTF-16 after its byte order mark, else
/// the bytes as Latin-1 (PDF's document encoding is near enough for a
/// layer's name).
pub(crate) fn text_string(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xfe, 0xff]) {
        let units: Vec<u16> = rest
            .chunks(2)
            .map(|c| u16::from_be_bytes([c[0], c.get(1).copied().unwrap_or(0)]))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    bytes.iter().map(|b| char::from(*b)).collect()
}
