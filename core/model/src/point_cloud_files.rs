// SPDX-License-Identifier: MIT
//! Point cloud files (mitcad#2240): the points of a scan read for a point
//! cloud item of the design ([`crate::PointCloud`]).
//!
//! - PLY, ASCII and binary (little- and big-endian): the `vertex`
//!   element's `x`, `y`, `z` of any numeric type and its colour when it has
//!   one (`red`, `green`, `blue`, or `r`, `g`, `b`, or `diffuse_red` …;
//!   bytes, 16-bit values or 0 to 1 floats). Other properties and elements
//!   (faces, edges) are passed over; an element before the vertices that
//!   has items but no properties is refused.
//! - XYZ and PTS text: a point per line, `x y z`, then optionally `r g b`
//!   (six numbers) or an intensity and `r g b` (seven or more, as PTS files
//!   write it); spaces, tabs, commas or semicolons between the numbers;
//!   lines starting with `#` or `//` and a PTS file's count line are
//!   skipped.
//! - CSV: comma (or semicolon) separated, with an optional header naming
//!   the columns (`x`, `y`, `z`, and `r`, `g`, `b` or `red`, `green`,
//!   `blue`); without a header as XYZ text.
//!
//! A file with more points than asked for is thinned evenly: every n-th
//! point is kept, with a warning. The file is untrusted: every count is
//! checked against its size, and a point that is not three finite numbers
//! is left out and counted.
//!
//! The file is streamed (mitcad#3363): read in bounded batches from its
//! path, never whole into memory, so a survey scan of many gigabytes is
//! thinned to the points asked for ([`Keep::Most`]) or written whole, every
//! valid point with its colour, into a point data file on disk
//! ([`Keep::All`], [`crate::point_cloud_store`]). A PLY file is read once
//! (its header gives the count), a text file twice (counted first, to thin
//! evenly and to tell its colours' scale). Progress is reported and a
//! cancel stops the read between batches ([`ReadError::Cancelled`]).

use std::cell::Cell;
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::rc::Rc;

use crate::point_cloud_store::StoreWriter;

/// Points kept from a file unless another number is asked for.
pub const DEFAULT_MAX_POINTS: usize = 2_000_000;
/// The most points a cloud keeps in memory (a full import keeps any number
/// on disk, [`crate::point_cloud_store`]).
pub const MAX_POINTS: usize = 20_000_000;
/// The largest point cloud file read from bytes given in memory (a file
/// read from its path is streamed and has no limit).
pub const MAX_FILE_BYTES: usize = 1 << 30;
/// The largest coordinate (mm) of a cloud's origin and of a point from it.
pub const MAX_COORD: f64 = 1e9;
/// Points read between two progress reports (and cancel checks).
const PROGRESS_POINTS: usize = 1 << 16;
/// The longest line of a text file or a PLY header, bytes.
const LINE_LIMIT: usize = 1 << 20;
/// The longest PLY header, bytes.
const HEADER_LIMIT: u64 = 1 << 16;
/// The bytes of fixed-size PLY rows read at once.
const BATCH_BYTES: usize = 1 << 20;

/// A point cloud as read from a file, in millimetres.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CloudRead {
    /// The points kept, in the file's order (none when every point went
    /// into a point data file, [`Keep::All`]).
    pub points: Vec<[f64; 3]>,
    /// The colour of each point kept, when the file has colours.
    pub colors: Option<Vec<[u8; 3]>>,
    /// The points the file holds (more than kept when it was thinned).
    pub file_points: usize,
    /// Every n-th point was kept (1: all).
    pub step: usize,
    /// Points left out as not three finite numbers.
    pub unreadable: usize,
    /// Whether the file has colours.
    pub colored: bool,
    /// In words, for the user (thinning, unreadable points).
    pub warnings: Vec<String>,
}

/// A point cloud file: its bytes given in memory, or its path, read in
/// batches.
#[derive(Debug, Clone, PartialEq)]
pub enum CloudFile {
    Bytes(Vec<u8>),
    Path(PathBuf),
}

/// What a read keeps of the file's points.
pub enum Keep<'w> {
    /// At most this many points, in memory, thinned evenly beyond that.
    Most(usize),
    /// Every valid point and its colour, written into a point data file.
    All(&'w mut StoreWriter),
}

/// Why a read stopped.
#[derive(Debug, Clone, PartialEq)]
pub enum ReadError {
    /// The file (or the settings) cannot be read as a point cloud, in
    /// words.
    Invalid(String),
    /// The read was cancelled.
    Cancelled,
}

impl From<String> for ReadError {
    fn from(why: String) -> Self {
        Self::Invalid(why)
    }
}

impl From<&str> for ReadError {
    fn from(why: &str) -> Self {
        Self::Invalid(why.to_owned())
    }
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(why) => f.write_str(why),
            Self::Cancelled => f.write_str("the point cloud's import was cancelled"),
        }
    }
}

/// Whether a path names a point cloud file the reader takes, by its
/// extension (any case): `.ply`, `.xyz`, `.pts`, `.csv`, `.txt`.
pub fn is_point_cloud_path(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| {
            ["ply", "xyz", "pts", "csv", "txt"]
                .iter()
                .any(|x| e.eq_ignore_ascii_case(x))
        })
}

/// Reads a point cloud file: PLY by its first line whatever its name, CSV
/// by a `.csv` name, else XYZ text. Lengths are `scale` millimetres each;
/// at most `max_points` points are kept (thinned evenly beyond that).
pub fn read_point_cloud(
    bytes: &[u8],
    file_name: &str,
    scale: f64,
    max_points: usize,
) -> Result<CloudRead, String> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(format!(
            "the file is {} MB, more than the {} MB a point cloud is read from in memory",
            bytes.len() >> 20,
            MAX_FILE_BYTES >> 20
        ));
    }
    let source = Source::Bytes(bytes);
    read_source(
        &source,
        file_name,
        scale,
        Keep::Most(max_points),
        &mut |_, _| true,
    )
    .map_err(|e| e.to_string())
}

/// Reads a point cloud file (see [`read_point_cloud`]) in bounded batches:
/// its bytes, or its path streamed whatever its size. `keep` says what is
/// kept; `progress` is told the bytes read of the bytes to read (a text
/// file is read twice) between batches and stops the read by returning
/// false.
pub fn read_cloud_file(
    file: &CloudFile,
    file_name: &str,
    scale: f64,
    keep: Keep<'_>,
    progress: &mut dyn FnMut(u64, u64) -> bool,
) -> Result<CloudRead, ReadError> {
    let source = match file {
        CloudFile::Bytes(bytes) => {
            if bytes.len() > MAX_FILE_BYTES {
                return Err(ReadError::Invalid(format!(
                    "the file is {} MB, more than the {} MB a point cloud is read from in memory: \
                     give its path instead",
                    bytes.len() >> 20,
                    MAX_FILE_BYTES >> 20
                )));
            }
            Source::Bytes(bytes)
        }
        CloudFile::Path(path) => Source::Path(path),
    };
    read_source(&source, file_name, scale, keep, progress)
}

fn read_source(
    source: &Source<'_>,
    file_name: &str,
    scale: f64,
    keep: Keep<'_>,
    progress: &mut dyn FnMut(u64, u64) -> bool,
) -> Result<CloudRead, ReadError> {
    if !(scale > 0.0 && scale.is_finite()) {
        return Err(ReadError::Invalid(format!(
            "the length unit's size must be greater than zero, got {scale}"
        )));
    }
    if let Keep::Most(max_points) = keep
        && (max_points == 0 || max_points > MAX_POINTS)
    {
        return Err(ReadError::Invalid(format!(
            "the most points to keep must be from 1 to {MAX_POINTS}, got {max_points}"
        )));
    }
    let total = source.len()?;
    let counter = Rc::new(Cell::new(0u64));
    let mut input = source.open(&counter)?;
    let ply = input
        .fill_buf()
        .map_err(|e| ReadError::Invalid(format!("the file cannot be read: {e}")))?
        .starts_with(b"ply");
    let passes = if ply { 1 } else { 2 };
    let reported = counter.clone();
    let mut tick = || progress(reported.get(), total.saturating_mul(passes));
    // Told at once: a read cancelled before it starts reads nothing.
    if !tick() {
        return Err(ReadError::Cancelled);
    }
    let mut read = if ply {
        ply::read(&mut input, total, keep, scale, &mut tick)?
    } else {
        drop(input);
        let csv = std::path::Path::new(file_name)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("csv"));
        text::read(source, &counter, csv, keep, scale, &mut tick)?
    };
    if read.file_points == 0 {
        return Err(ReadError::Invalid("the file holds no points".to_owned()));
    }
    if read.step > 1 {
        read.warnings.push(format!(
            "the file holds {} points: every {} kept, {} in all",
            read.file_points,
            ordinal(read.step),
            read.points.len()
        ));
    }
    if read.unreadable > 0 {
        read.warnings.push(if read.unreadable == 1 {
            "a point that is not three finite numbers was left out".to_owned()
        } else {
            format!(
                "{} points that are not three finite numbers were left out",
                read.unreadable
            )
        });
    }
    Ok(read)
}

/// The step that keeps at most `max` of `count` points evenly.
pub fn thinning_step(count: usize, max: usize) -> usize {
    count.div_ceil(max.max(1)).max(1)
}

/// "2nd", "3rd", "10th".
fn ordinal(n: usize) -> String {
    let suffix = match (n % 10, n % 100) {
        (1, r) if r != 11 => "st",
        (2, r) if r != 12 => "nd",
        (3, r) if r != 13 => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

/// A colour channel as a byte: a 0 to 1 float scaled, else a byte value.
fn channel(value: f64, fraction: bool) -> u8 {
    let v = if fraction { value * 255.0 } else { value };
    // Clamped to 0..=255 first: the cast is exact.
    v.round().clamp(0.0, 255.0) as u8
}

fn io_error(e: std::io::Error) -> ReadError {
    ReadError::Invalid(format!("the file cannot be read: {e}"))
}

/// Where a file's bytes come from: memory, or a path opened for each pass.
enum Source<'a> {
    Bytes(&'a [u8]),
    Path(&'a std::path::Path),
}

impl Source<'_> {
    fn len(&self) -> Result<u64, ReadError> {
        match self {
            Self::Bytes(bytes) => Ok(bytes.len() as u64),
            Self::Path(path) => std::fs::metadata(path)
                .map(|m| m.len())
                .map_err(|e| ReadError::Invalid(format!("the file cannot be read: {e}"))),
        }
    }

    /// The bytes from the start, counted into `counter`.
    fn open(&self, counter: &Rc<Cell<u64>>) -> Result<Counting<'_>, ReadError> {
        let inner: Box<dyn BufRead + '_> = match self {
            Self::Bytes(bytes) => Box::new(*bytes),
            Self::Path(path) => Box::new(BufReader::with_capacity(
                1 << 20,
                std::fs::File::open(path)
                    .map_err(|e| ReadError::Invalid(format!("the file cannot be read: {e}")))?,
            )),
        };
        Ok(Counting {
            inner,
            counter: counter.clone(),
        })
    }
}

/// A reader that counts the bytes taken from it, for the progress.
struct Counting<'a> {
    inner: Box<dyn BufRead + 'a>,
    counter: Rc<Cell<u64>>,
}

impl Read for Counting<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.counter.set(self.counter.get() + n as u64);
        Ok(n)
    }
}

impl BufRead for Counting<'_> {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        self.inner.fill_buf()
    }

    fn consume(&mut self, amount: usize) {
        self.counter.set(self.counter.get() + amount as u64);
        self.inner.consume(amount);
    }
}

/// The next line (without its end) into `line`; false at the end of the
/// file. A line longer than [`LINE_LIMIT`] is refused, so a file without
/// line ends is not taken into memory whole.
fn next_line(input: &mut dyn BufRead, line: &mut Vec<u8>) -> Result<bool, ReadError> {
    line.clear();
    let mut any = false;
    loop {
        let (done, used) = {
            let buf = input.fill_buf().map_err(io_error)?;
            if buf.is_empty() {
                return Ok(any);
            }
            match buf.iter().position(|&b| b == b'\n') {
                Some(i) => {
                    line.extend_from_slice(&buf[..i]);
                    (true, i + 1)
                }
                None => {
                    line.extend_from_slice(buf);
                    (false, buf.len())
                }
            }
        };
        input.consume(used);
        any = true;
        if line.len() > LINE_LIMIT {
            return Err(ReadError::Invalid(format!(
                "a line of the file is longer than {} kB: it is no point cloud file of lines",
                LINE_LIMIT >> 10
            )));
        }
        if done {
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            return Ok(true);
        }
    }
}

/// Collects the points kept (or writes every point into the point data
/// file), scales them and counts the rest; reports the progress.
struct Keeper<'a> {
    scale: f64,
    step: usize,
    /// Index of the next readable point.
    index: usize,
    unreadable: usize,
    colored: bool,
    points: Vec<[f64; 3]>,
    colors: Option<Vec<[u8; 3]>>,
    store: Option<&'a mut StoreWriter>,
    /// Points since the last progress report.
    ticks: usize,
    progress: &'a mut dyn FnMut() -> bool,
}

impl<'a> Keeper<'a> {
    fn new(
        count: usize,
        colored: bool,
        keep: Keep<'a>,
        scale: f64,
        progress: &'a mut dyn FnMut() -> bool,
    ) -> Self {
        let (step, max, store) = match keep {
            Keep::Most(max) => (thinning_step(count, max), max, None),
            Keep::All(store) => {
                store.set_colored(colored);
                (1, 0, Some(store))
            }
        };
        let capacity = if store.is_some() {
            0
        } else {
            count.div_ceil(step).min(max)
        };
        Self {
            scale,
            step,
            index: 0,
            unreadable: 0,
            colored,
            points: Vec::with_capacity(capacity),
            colors: (colored && store.is_none()).then(|| Vec::with_capacity(capacity)),
            store,
            ticks: 0,
            progress,
        }
    }

    fn tick(&mut self) -> Result<(), ReadError> {
        self.ticks += 1;
        if self.ticks >= PROGRESS_POINTS {
            self.ticks = 0;
            if !(self.progress)() {
                return Err(ReadError::Cancelled);
            }
        }
        Ok(())
    }

    fn push(&mut self, point: [f64; 3], color: Option<[u8; 3]>) -> Result<(), ReadError> {
        self.tick()?;
        if !point.iter().all(|c| c.is_finite()) {
            self.unreadable += 1;
            return Ok(());
        }
        let keep = self.index.is_multiple_of(self.step);
        self.index += 1;
        if !keep {
            return Ok(());
        }
        let point = if self.scale == 1.0 {
            point
        } else {
            point.map(|c| c * self.scale)
        };
        let color = if self.colored {
            Some(color.unwrap_or([255; 3]))
        } else {
            None
        };
        if let Some(store) = self.store.as_deref_mut() {
            if !point.iter().all(|c| c.is_finite() && c.abs() <= MAX_COORD) {
                return Err(ReadError::Invalid(
                    "a point of the cloud is not a finite place in range".to_owned(),
                ));
            }
            return store.push(point, color).map_err(|e| {
                ReadError::Invalid(format!("the point data could not be written: {e}"))
            });
        }
        self.points.push(point);
        if let (Some(colors), Some(color)) = (&mut self.colors, color) {
            colors.push(color);
        }
        Ok(())
    }

    fn unreadable(&mut self) -> Result<(), ReadError> {
        self.tick()?;
        self.unreadable += 1;
        Ok(())
    }

    fn finish(self) -> CloudRead {
        CloudRead {
            points: self.points,
            colors: self.colors,
            // The unreadable ones are no points of the file.
            file_points: self.index,
            step: self.step,
            unreadable: self.unreadable,
            colored: self.colored,
            warnings: Vec::new(),
        }
    }
}

mod ply {
    //! PLY: the header, then the vertex element's rows, read in batches.

    use std::io::BufRead;

    use super::{
        BATCH_BYTES, CloudRead, HEADER_LIMIT, Keep, Keeper, ReadError, channel, io_error, next_line,
    };

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Format {
        Ascii,
        Little,
        Big,
    }

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Scalar {
        I8,
        U8,
        I16,
        U16,
        I32,
        U32,
        F32,
        F64,
    }

    impl Scalar {
        fn parse(name: &str) -> Option<Self> {
            Some(match name {
                "char" | "int8" => Self::I8,
                "uchar" | "uint8" => Self::U8,
                "short" | "int16" => Self::I16,
                "ushort" | "uint16" => Self::U16,
                "int" | "int32" => Self::I32,
                "uint" | "uint32" => Self::U32,
                "float" | "float32" => Self::F32,
                "double" | "float64" => Self::F64,
                _ => return None,
            })
        }

        fn size(self) -> usize {
            match self {
                Self::I8 | Self::U8 => 1,
                Self::I16 | Self::U16 => 2,
                Self::I32 | Self::U32 | Self::F32 => 4,
                Self::F64 => 8,
            }
        }

        fn is_float(self) -> bool {
            matches!(self, Self::F32 | Self::F64)
        }

        /// The value at the start of `b` (at least `size` bytes).
        fn value(self, b: &[u8], little: bool) -> f64 {
            macro_rules! num {
                ($t:ty, $n:expr) => {{
                    let mut a = [0u8; $n];
                    a.copy_from_slice(&b[..$n]);
                    if little {
                        <$t>::from_le_bytes(a)
                    } else {
                        <$t>::from_be_bytes(a)
                    }
                }};
            }
            match self {
                Self::I8 => f64::from(num!(i8, 1)),
                Self::U8 => f64::from(num!(u8, 1)),
                Self::I16 => f64::from(num!(i16, 2)),
                Self::U16 => f64::from(num!(u16, 2)),
                Self::I32 => f64::from(num!(i32, 4)),
                Self::U32 => f64::from(num!(u32, 4)),
                Self::F32 => f64::from(num!(f32, 4)),
                Self::F64 => num!(f64, 8),
            }
        }
    }

    #[derive(Debug, Clone)]
    enum Property {
        Scalar(String, Scalar),
        /// A list: its count's type and its items' type.
        List(Scalar, Scalar),
    }

    #[derive(Debug, Clone)]
    struct Element {
        name: String,
        count: usize,
        properties: Vec<Property>,
    }

    struct Header {
        format: Format,
        elements: Vec<Element>,
        /// The header's bytes, its last line's end included.
        size: u64,
    }

    /// The header's lines up to `end_header`, read from the start of the
    /// file.
    fn header(input: &mut dyn BufRead) -> Result<Header, ReadError> {
        let no_end = || ReadError::Invalid("the PLY file has no end_header line".to_owned());
        let mut text = Vec::new();
        let mut line = Vec::new();
        let mut size = 0u64;
        loop {
            let before = text.len();
            if !next_line(input, &mut line).map_err(|_| no_end())? {
                return Err(no_end());
            }
            // The line and its end (\n; a \r was taken off).
            size += line.len() as u64 + 1;
            if size > HEADER_LIMIT {
                return Err(no_end());
            }
            if line.trim_ascii().starts_with(b"end_header") {
                text.truncate(before);
                break;
            }
            text.extend_from_slice(&line);
            text.push(b'\n');
        }
        let text = std::str::from_utf8(&text)
            .map_err(|_| ReadError::Invalid("the PLY file's header is not text".to_owned()))?;
        let mut format = None;
        let mut elements: Vec<Element> = Vec::new();
        for line in text.lines().skip(1) {
            let words: Vec<&str> = line.split_whitespace().collect();
            match words.as_slice() {
                ["format", kind, ..] => {
                    format = Some(match *kind {
                        "ascii" => Format::Ascii,
                        "binary_little_endian" => Format::Little,
                        "binary_big_endian" => Format::Big,
                        other => {
                            return Err(format!("the PLY format {other} is not known").into());
                        }
                    });
                }
                ["element", name, count] => {
                    let count = count
                        .parse::<usize>()
                        .map_err(|_| format!("the PLY element {name} has no count"))?;
                    elements.push(Element {
                        name: (*name).to_owned(),
                        count,
                        properties: Vec::new(),
                    });
                }
                ["property", "list", count, item, name] => {
                    let element = elements
                        .last_mut()
                        .ok_or("a PLY property comes before its element")?;
                    let (Some(count), Some(item)) = (Scalar::parse(count), Scalar::parse(item))
                    else {
                        return Err(
                            format!("the PLY list {name} has a type that is not known").into()
                        );
                    };
                    element.properties.push(Property::List(count, item));
                }
                ["property", kind, name] => {
                    let element = elements
                        .last_mut()
                        .ok_or("a PLY property comes before its element")?;
                    let kind = Scalar::parse(kind).ok_or_else(|| {
                        format!("the PLY property {name} has a type that is not known")
                    })?;
                    element
                        .properties
                        .push(Property::Scalar((*name).to_owned(), kind));
                }
                _ => {} // comments, obj_info, blank lines
            }
        }
        let format = format.ok_or("the PLY file names no format")?;
        Ok(Header {
            format,
            elements,
            size,
        })
    }

    /// Which of the vertex's properties are the coordinates and colours,
    /// by their index among its properties.
    struct Columns {
        xyz: [usize; 3],
        rgb: Option<[usize; 3]>,
    }

    fn columns(vertex: &Element) -> Result<Columns, ReadError> {
        let index = |names: &[&str]| {
            vertex.properties.iter().position(|p| match p {
                Property::Scalar(n, _) => names.iter().any(|m| n.eq_ignore_ascii_case(m)),
                Property::List(..) => false,
            })
        };
        let (Some(x), Some(y), Some(z)) = (index(&["x"]), index(&["y"]), index(&["z"])) else {
            return Err("the PLY file's vertices have no x, y and z".into());
        };
        let rgb = match (
            index(&["red", "r", "diffuse_red"]),
            index(&["green", "g", "diffuse_green"]),
            index(&["blue", "b", "diffuse_blue"]),
        ) {
            (Some(r), Some(g), Some(b)) => Some([r, g, b]),
            _ => None,
        };
        Ok(Columns {
            xyz: [x, y, z],
            rgb,
        })
    }

    /// A colour channel of a property's value by its type.
    fn color_of(value: f64, kind: Scalar) -> u8 {
        match kind {
            Scalar::U16 | Scalar::I16 => channel(value / 257.0, false),
            k if k.is_float() => channel(value, true),
            _ => channel(value, false),
        }
    }

    pub(super) fn read(
        input: &mut dyn BufRead,
        total: u64,
        keep: Keep<'_>,
        scale: f64,
        progress: &mut dyn FnMut() -> bool,
    ) -> Result<CloudRead, ReadError> {
        let header = header(input)?;
        let at = header
            .elements
            .iter()
            .position(|e| e.name == "vertex")
            .ok_or("the PLY file has no vertex element")?;
        let data = total.saturating_sub(header.size);
        // The counts read up to the vertices are held to the data: an item
        // of an element with properties takes at least a byte (in ASCII a
        // line), so no count can be larger than the data's size, and an
        // element with items but no properties takes none and is refused
        // (mitcad#2527).
        for element in &header.elements[..=at] {
            if element.count > 0 && element.properties.is_empty() {
                return Err(format!(
                    "the PLY element {} has items but no properties",
                    element.name
                )
                .into());
            }
            if element.count as u64 > data {
                return Err(if element.name == "vertex" {
                    "the PLY file ends before its last vertex".into()
                } else {
                    "the PLY file ends before its vertices".into()
                });
            }
        }
        let vertex = &header.elements[at];
        let columns = columns(vertex)?;
        let kinds: Vec<Scalar> = vertex
            .properties
            .iter()
            .map(|p| match p {
                Property::Scalar(_, k) => *k,
                Property::List(_, k) => *k,
            })
            .collect();
        let mut keeper = Keeper::new(vertex.count, columns.rgb.is_some(), keep, scale, progress);
        let rows = Rows {
            before: &header.elements[..at],
            vertex,
            columns: &columns,
            kinds: &kinds,
        };
        match header.format {
            Format::Ascii => ascii(input, &rows, &mut keeper)?,
            Format::Little | Format::Big => {
                binary(
                    input,
                    data,
                    &rows,
                    header.format == Format::Little,
                    &mut keeper,
                )?;
            }
        }
        Ok(keeper.finish())
    }

    /// The elements to pass over and the vertex rows to read.
    struct Rows<'a> {
        before: &'a [Element],
        vertex: &'a Element,
        columns: &'a Columns,
        kinds: &'a [Scalar],
    }

    /// The next line that is not blank; false at the end.
    fn data_line(input: &mut dyn BufRead, line: &mut Vec<u8>) -> Result<bool, ReadError> {
        loop {
            if !next_line(input, line)? {
                return Ok(false);
            }
            if !line.trim_ascii().is_empty() {
                return Ok(true);
            }
        }
    }

    fn ascii(
        input: &mut dyn BufRead,
        rows: &Rows<'_>,
        keeper: &mut Keeper<'_>,
    ) -> Result<(), ReadError> {
        let mut line = Vec::new();
        // Elements before the vertices: a line per item, element by element
        // (their counts are not summed: a sum can overflow).
        for element in rows.before {
            for _ in 0..element.count {
                if !data_line(input, &mut line)? {
                    return Err("the PLY file ends before its vertices".into());
                }
            }
        }
        let vertex = rows.vertex;
        let has_lists = vertex
            .properties
            .iter()
            .any(|p| matches!(p, Property::List(..)));
        let mut values: Vec<f64> = Vec::new();
        for _ in 0..vertex.count {
            if !data_line(input, &mut line)? {
                return Err("the PLY file ends before its last vertex".into());
            }
            values.clear();
            values.extend(
                String::from_utf8_lossy(&line)
                    .split_whitespace()
                    .map(|w| w.parse::<f64>().unwrap_or(f64::NAN)),
            );
            // A vertex with a list property: each value's place moves by
            // the list's length; read it in order.
            let row: Vec<f64> = if has_lists {
                let mut row = Vec::with_capacity(vertex.properties.len());
                let mut k = 0;
                for p in &vertex.properties {
                    match p {
                        Property::Scalar(..) => {
                            row.push(values.get(k).copied().unwrap_or(f64::NAN));
                            k += 1;
                        }
                        Property::List(..) => {
                            let n = values.get(k).copied().unwrap_or(0.0);
                            row.push(f64::NAN);
                            // A count is a small whole number.
                            k += 1 + if n.is_finite() && n >= 0.0 {
                                n as usize
                            } else {
                                0
                            };
                        }
                    }
                }
                row
            } else {
                std::mem::take(&mut values)
            };
            if row.len() < vertex.properties.len() {
                keeper.unreadable()?;
            } else {
                let point = rows.columns.xyz.map(|i| row[i]);
                let color = rows
                    .columns
                    .rgb
                    .map(|rgb| rgb.map(|i| color_of(row[i], rows.kinds[i])));
                keeper.push(point, color)?;
            }
            if !has_lists {
                values = row;
            }
        }
        Ok(())
    }

    fn ended() -> ReadError {
        ReadError::Invalid("the PLY file ends before its last vertex".to_owned())
    }

    fn read_bytes(input: &mut dyn BufRead, buf: &mut [u8]) -> Result<(), ReadError> {
        input.read_exact(buf).map_err(|e| {
            if e.kind() == std::io::ErrorKind::UnexpectedEof {
                ended()
            } else {
                io_error(e)
            }
        })
    }

    /// Passes over `n` bytes.
    fn skip(input: &mut dyn BufRead, mut n: u64) -> Result<(), ReadError> {
        while n > 0 {
            let available = input.fill_buf().map_err(io_error)?.len();
            if available == 0 {
                return Err(ended());
            }
            // At most `available`, which is a usize.
            let k = (available as u64).min(n) as usize;
            input.consume(k);
            n -= k as u64;
        }
        Ok(())
    }

    /// A list's count, read; refused when it is no whole number.
    fn list_count(input: &mut dyn BufRead, kind: Scalar, little: bool) -> Result<u64, ReadError> {
        let mut b = [0u8; 8];
        read_bytes(input, &mut b[..kind.size()])?;
        let n = kind.value(&b, little);
        if !(n.is_finite() && n >= 0.0) {
            return Err(ended());
        }
        // A count is a whole number within the file.
        Ok(n as u64)
    }

    /// Passes over a row of an element, reading its lists' counts.
    fn skip_row(
        input: &mut dyn BufRead,
        element: &Element,
        little: bool,
    ) -> Result<u64, ReadError> {
        let mut size = 0u64;
        for p in &element.properties {
            match p {
                Property::Scalar(_, k) => {
                    skip(input, k.size() as u64)?;
                    size += k.size() as u64;
                }
                Property::List(count, item) => {
                    let n = list_count(input, *count, little)?;
                    let bytes = n.checked_mul(item.size() as u64).ok_or_else(ended)?;
                    skip(input, bytes)?;
                    size = size
                        .checked_add(count.size() as u64 + bytes)
                        .ok_or_else(ended)?;
                }
            }
        }
        Ok(size)
    }

    fn binary(
        input: &mut dyn BufRead,
        data: u64,
        rows: &Rows<'_>,
        little: bool,
        keeper: &mut Keeper<'_>,
    ) -> Result<(), ReadError> {
        let mut at = 0u64;
        for element in rows.before {
            for _ in 0..element.count {
                at = at
                    .checked_add(skip_row(input, element, little)?)
                    .ok_or_else(ended)?;
            }
        }
        let vertex = rows.vertex;
        let kinds = rows.kinds;
        let fixed = vertex
            .properties
            .iter()
            .all(|p| matches!(p, Property::Scalar(..)));
        // Each property's offset in a row without lists.
        let offsets: Vec<usize> = kinds
            .iter()
            .scan(0usize, |o, k| {
                let here = *o;
                *o += k.size();
                Some(here)
            })
            .collect();
        let stride: usize = kinds.iter().map(|k| k.size()).sum();
        if fixed {
            let need = (vertex.count as u64)
                .checked_mul(stride as u64)
                .ok_or_else(ended)?;
            if data.saturating_sub(at) < need {
                return Err(ended());
            }
            // Whole rows a batch at a time.
            let per_batch = (BATCH_BYTES / stride.max(1)).max(1);
            let mut batch = vec![0u8; per_batch * stride];
            let mut left = vertex.count;
            while left > 0 {
                let n = left.min(per_batch);
                let bytes = &mut batch[..n * stride];
                read_bytes(input, bytes)?;
                for row in bytes.chunks_exact(stride) {
                    take(row, &offsets, rows, little, keeper)?;
                }
                left -= n;
            }
            return Ok(());
        }
        // Rows with lists: property by property, the lists' items passed
        // over (only scalars are read).
        let mut row = Vec::with_capacity(stride);
        let mut own = Vec::with_capacity(kinds.len());
        for _ in 0..vertex.count {
            row.clear();
            own.clear();
            for p in &vertex.properties {
                own.push(row.len());
                match p {
                    Property::Scalar(_, k) => {
                        let start = row.len();
                        row.resize(start + k.size(), 0);
                        read_bytes(input, &mut row[start..])?;
                    }
                    Property::List(count, item) => {
                        let n = list_count(input, *count, little)?;
                        let bytes = n.checked_mul(item.size() as u64).ok_or_else(ended)?;
                        skip(input, bytes)?;
                        // Its place holds a value that is never read.
                        row.resize(row.len() + item.size(), 0);
                    }
                }
            }
            take(&row, &own, rows, little, keeper)?;
        }
        Ok(())
    }

    /// A vertex row's point and colour, given to the keeper.
    fn take(
        row: &[u8],
        offsets: &[usize],
        rows: &Rows<'_>,
        little: bool,
        keeper: &mut Keeper<'_>,
    ) -> Result<(), ReadError> {
        let value = |i: usize| rows.kinds[i].value(&row[offsets[i]..], little);
        let point = rows.columns.xyz.map(value);
        let color = rows
            .columns
            .rgb
            .map(|rgb| rgb.map(|i| color_of(value(i), rows.kinds[i])));
        keeper.push(point, color)
    }
}

mod text {
    //! XYZ, PTS and CSV text, line by line.

    use std::cell::Cell;
    use std::rc::Rc;

    use super::{CloudRead, Keep, Keeper, PROGRESS_POINTS, ReadError, Source, channel, next_line};

    /// The columns a CSV header names.
    struct Named {
        xyz: [usize; 3],
        rgb: Option<[usize; 3]>,
    }

    fn split(line: &str) -> impl Iterator<Item = &str> {
        line.split(|c: char| c.is_whitespace() || c == ',' || c == ';')
            .filter(|w| !w.is_empty())
    }

    fn comment(line: &str) -> bool {
        line.starts_with('#') || line.starts_with("//")
    }

    /// The columns of a CSV header line, when it names x, y and z.
    fn header(line: &str) -> Option<Named> {
        let names: Vec<String> = line
            .split([',', ';', '\t'])
            .map(|w| w.trim().trim_matches('"').to_ascii_lowercase())
            .collect();
        let at = |options: &[&str]| names.iter().position(|n| options.contains(&n.as_str()));
        let xyz = [at(&["x"])?, at(&["y"])?, at(&["z"])?];
        let rgb = match (at(&["r", "red"]), at(&["g", "green"]), at(&["b", "blue"])) {
            (Some(r), Some(g), Some(b)) => Some([r, g, b]),
            _ => None,
        };
        Some(Named { xyz, rgb })
    }

    /// A line's point and colour by position: `x y z`, `x y z r g b`, or
    /// `x y z i r g b` (PTS); None for a line that is no point (fewer than
    /// three numbers).
    type Read = Option<([f64; 3], Option<[f64; 3]>)>;

    fn by_position(line: &str) -> Read {
        let values: Vec<f64> = split(line)
            .map(|w| w.parse::<f64>().unwrap_or(f64::NAN))
            .collect();
        if values.len() < 3 {
            return None;
        }
        let point = [values[0], values[1], values[2]];
        let color = match values.len() {
            6 => Some([values[3], values[4], values[5]]),
            n if n >= 7 => Some([values[4], values[5], values[6]]),
            _ => None,
        };
        Some((point, color))
    }

    fn by_name(line: &str, named: &Named) -> Read {
        let values: Vec<f64> = line
            .split([',', ';', '\t'])
            .map(|w| {
                w.trim()
                    .trim_matches('"')
                    .parse::<f64>()
                    .unwrap_or(f64::NAN)
            })
            .collect();
        let get = |i: usize| values.get(i).copied();
        let point = [get(named.xyz[0])?, get(named.xyz[1])?, get(named.xyz[2])?];
        let color = named
            .rgb
            .and_then(|[r, g, b]| Some([get(r)?, get(g)?, get(b)?]));
        Some((point, color))
    }

    /// What [`lines`] gives each line to.
    type EachLine<'e> = dyn FnMut(&str, Option<&Named>) -> Result<(), ReadError> + 'e;

    /// Whether a line starts like a number (a point's line, or a PTS count).
    fn numeric(line: &str) -> bool {
        line.chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit() || matches!(c, '-' | '+' | '.'))
    }

    /// Goes through the file's lines that are no comment: the first, when
    /// it is no number, is a header (a CSV file's names its columns; another
    /// file's is passed over); `each` is given every other line, trimmed,
    /// and the header's columns.
    fn lines(
        source: &Source<'_>,
        counter: &Rc<Cell<u64>>,
        csv: bool,
        each: &mut EachLine<'_>,
    ) -> Result<(), ReadError> {
        let mut input = source.open(counter)?;
        let mut raw = Vec::new();
        let mut first = true;
        let mut named = None;
        while next_line(&mut input, &mut raw)? {
            let text = String::from_utf8_lossy(&raw);
            let line = text.trim();
            if line.is_empty() || comment(line) {
                continue;
            }
            if std::mem::take(&mut first) && !numeric(line) {
                named = if csv { header(line) } else { None };
                continue;
            }
            each(line, named.as_ref())?;
        }
        Ok(())
    }

    fn parse(line: &str, named: Option<&Named>) -> Read {
        match named {
            Some(named) => by_name(line, named),
            None => by_position(line),
        }
    }

    pub(super) fn read(
        source: &Source<'_>,
        counter: &Rc<Cell<u64>>,
        csv: bool,
        keep: Keep<'_>,
        scale: f64,
        progress: &mut dyn FnMut() -> bool,
    ) -> Result<CloudRead, ReadError> {
        // The points, counted first to thin evenly; the colours are bytes
        // unless every channel of the first coloured point is at most 1.
        let mut count = 0usize;
        let mut fraction = None;
        let mut ticks = 0usize;
        lines(source, counter, csv, &mut |line, named| {
            ticks += 1;
            if ticks >= PROGRESS_POINTS {
                ticks = 0;
                if !progress() {
                    return Err(ReadError::Cancelled);
                }
            }
            if let Some((_, color)) = parse(line, named) {
                count += 1;
                if fraction.is_none()
                    && let Some(c) = color
                {
                    fraction = Some(c.iter().all(|v| *v <= 1.0));
                }
            }
            Ok(())
        })?;
        let colored = fraction.is_some();
        let fraction = fraction.unwrap_or(false);
        let mut keeper = Keeper::new(count, colored, keep, scale, progress);
        lines(
            source,
            counter,
            csv,
            &mut |line, named| match parse(line, named) {
                Some((point, color)) => {
                    let color = color.map(|c| c.map(|v| channel(v, fraction)));
                    keeper.push(point, color)
                }
                // A PTS file's count, or a line that is no point.
                None if split(line).count() <= 1 => Ok(()),
                None => keeper.unreadable(),
            },
        )?;
        Ok(keeper.finish())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ascii_ply(points: &[[f64; 3]], colors: Option<&[[u8; 3]]>) -> Vec<u8> {
        let mut text = format!(
            "ply\nformat ascii 1.0\ncomment made by a test\nelement vertex {}\nproperty float x\nproperty float y\nproperty float z\n",
            points.len()
        );
        if colors.is_some() {
            text.push_str("property uchar red\nproperty uchar green\nproperty uchar blue\n");
        }
        text.push_str("element face 1\nproperty list uchar int vertex_indices\nend_header\n");
        for (i, p) in points.iter().enumerate() {
            text.push_str(&format!("{} {} {}", p[0], p[1], p[2]));
            if let Some(c) = colors {
                text.push_str(&format!(" {} {} {}", c[i][0], c[i][1], c[i][2]));
            }
            text.push('\n');
        }
        text.push_str("3 0 1 2\n");
        text.into_bytes()
    }

    fn binary_ply(points: &[[f64; 3]], little: bool) -> Vec<u8> {
        let format = if little {
            "binary_little_endian"
        } else {
            "binary_big_endian"
        };
        // A face element before the vertices, to be passed over; doubles
        // and a byte of intensity between the coordinates and the colour.
        let mut bytes = format!(
            "ply\nformat {format} 1.0\nelement face 1\nproperty list uchar int vertex_indices\nelement vertex {}\nproperty double x\nproperty double y\nproperty double z\nproperty uchar intensity\nproperty ushort red\nproperty ushort green\nproperty ushort blue\nend_header\n",
            points.len()
        )
        .into_bytes();
        let int = |v: i32| {
            if little {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            }
        };
        bytes.push(3);
        for i in 0..3 {
            bytes.extend_from_slice(&int(i));
        }
        for p in points {
            for c in p {
                bytes.extend_from_slice(&if little {
                    c.to_le_bytes()
                } else {
                    c.to_be_bytes()
                });
            }
            bytes.push(7);
            for v in [65535u16, 0, 32896] {
                bytes.extend_from_slice(&if little {
                    v.to_le_bytes()
                } else {
                    v.to_be_bytes()
                });
            }
        }
        bytes
    }

    const POINTS: [[f64; 3]; 4] = [
        [0.0, 0.0, 0.0],
        [1.5, -2.0, 3.25],
        [10.0, 20.0, 30.0],
        [-4.0, 5.5, 0.125],
    ];

    #[test]
    fn ascii_ply_points_and_colours() {
        let colors = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [10, 20, 30]];
        let read =
            read_point_cloud(&ascii_ply(&POINTS, Some(&colors)), "scan.ply", 1.0, 100).unwrap();
        assert_eq!(read.points, POINTS.to_vec());
        assert_eq!(read.colors, Some(colors.to_vec()));
        assert_eq!(read.file_points, 4);
        assert_eq!(read.step, 1);
        assert!(read.warnings.is_empty());
        // Without colours, and in centimetres.
        let read = read_point_cloud(&ascii_ply(&POINTS, None), "scan.ply", 10.0, 100).unwrap();
        assert_eq!(read.colors, None);
        assert_eq!(read.points[1], [15.0, -20.0, 32.5]);
    }

    #[test]
    fn binary_ply_both_byte_orders() {
        for little in [true, false] {
            let read =
                read_point_cloud(&binary_ply(&POINTS, little), "scan.PLY", 1.0, 100).unwrap();
            assert_eq!(read.points, POINTS.to_vec(), "little endian {little}");
            assert_eq!(read.colors.as_ref().unwrap()[0], [255, 0, 128]);
        }
    }

    #[test]
    fn a_ply_that_ends_early_is_refused() {
        let mut bytes = binary_ply(&POINTS, true);
        bytes.truncate(bytes.len() - 5);
        let error = read_point_cloud(&bytes, "scan.ply", 1.0, 100).unwrap_err();
        assert!(error.contains("ends before"), "{error}");
        assert!(read_point_cloud(b"ply\nformat ascii 1.0\n", "a.ply", 1.0, 10).is_err());
    }

    /// mitcad#2527: an element with the largest count and no properties
    /// before the vertices took no bytes per item and was looped over for
    /// its whole count; counts larger than the file overflowed the ASCII
    /// sum. Both formats are refused at once.
    #[test]
    fn a_ply_with_counts_beyond_the_file_is_refused_at_once() {
        for format in ["ascii", "binary_little_endian", "binary_big_endian"] {
            let mut bytes = format!(
                "ply\nformat {format} 1.0\nelement junk 18446744073709551615\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nend_header\n"
            )
            .into_bytes();
            if format == "ascii" {
                bytes.extend_from_slice(b"1 2 3\n");
            } else {
                bytes.extend_from_slice(&[0u8; 12]);
            }
            let started = std::time::Instant::now();
            let error = read_point_cloud(&bytes, "scan.ply", 1.0, 100).unwrap_err();
            assert!(error.contains("no properties"), "{format}: {error}");
            mitcad_test_time::assert_within(
                &format!("reading the {format} file"),
                started.elapsed(),
                std::time::Duration::from_secs(5),
            );
            // Two elements with properties whose counts sum past usize.
            let mut bytes = format!(
                "ply\nformat {format} 1.0\nelement a 18446744073709551615\nproperty uchar v\nelement b 18446744073709551615\nproperty uchar v\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nend_header\n"
            )
            .into_bytes();
            bytes.extend_from_slice(b"1 2 3\n");
            let error = read_point_cloud(&bytes, "scan.ply", 1.0, 100).unwrap_err();
            assert!(
                error.contains("ends before its vertices"),
                "{format}: {error}"
            );
            // A vertex count beyond the file.
            let bytes = format!(
                "ply\nformat {format} 1.0\nelement vertex 1000000\nproperty float x\nproperty float y\nproperty float z\nend_header\n1 2 3\n"
            )
            .into_bytes();
            let error = read_point_cloud(&bytes, "scan.ply", 1.0, 100).unwrap_err();
            assert!(
                error.contains("ends before its last vertex"),
                "{format}: {error}"
            );
        }
    }

    #[test]
    fn xyz_and_pts_text() {
        let xyz = "# a scan\n0 0 0\n1.5,-2,3.25\n10;20;30\n-4\t5.5\t0.125\n";
        let read = read_point_cloud(xyz.as_bytes(), "scan.xyz", 1.0, 100).unwrap();
        assert_eq!(read.points, POINTS.to_vec());
        assert_eq!(read.colors, None);
        // PTS: a count line, then x y z intensity r g b.
        let pts = "2\n1 2 3 -500 255 128 0\n4 5 6 12 0 0 255\n";
        let read = read_point_cloud(pts.as_bytes(), "scan.pts", 1.0, 100).unwrap();
        assert_eq!(read.points, vec![[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]);
        assert_eq!(read.colors, Some(vec![[255, 128, 0], [0, 0, 255]]));
        // Colours from 0 to 1.
        let read = read_point_cloud(b"1 2 3 1 0.5 0\n", "a.xyz", 1.0, 10).unwrap();
        assert_eq!(read.colors, Some(vec![[255, 128, 0]]));
        // A point that is no number is left out with a warning.
        let read = read_point_cloud(b"1 2 3\n4 five 6\n7 8 9\n", "a.xyz", 1.0, 10).unwrap();
        assert_eq!(read.points.len(), 2);
        assert_eq!(read.unreadable, 1);
        assert_eq!(read.warnings.len(), 1);
        assert!(read_point_cloud(b"no points here\n", "a.xyz", 1.0, 10).is_err());
    }

    #[test]
    fn csv_with_a_header_names_its_columns() {
        let csv = "id,Z,X,Y,red,green,blue\n1,3,1,2,255,0,0\n2,6,4,5,0,255,0\n";
        let read = read_point_cloud(csv.as_bytes(), "scan.csv", 1.0, 100).unwrap();
        assert_eq!(read.points, vec![[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]);
        assert_eq!(read.colors, Some(vec![[255, 0, 0], [0, 255, 0]]));
        // Without a header: by position.
        let read = read_point_cloud(b"1,2,3\n4,5,6\n", "scan.csv", 1.0, 100).unwrap();
        assert_eq!(read.points.len(), 2);
    }

    #[test]
    fn thinning_keeps_every_nth_point() {
        let text: String = (0..10).map(|i| format!("{i} 0 0\n")).collect();
        let read = read_point_cloud(text.as_bytes(), "a.xyz", 1.0, 4).unwrap();
        // 10 points, at most 4: every 3rd, starting with the first.
        assert_eq!(read.step, 3);
        let xs: Vec<f64> = read.points.iter().map(|p| p[0]).collect();
        assert_eq!(xs, vec![0.0, 3.0, 6.0, 9.0]);
        assert_eq!(read.file_points, 10);
        assert!(
            read.warnings[0].contains("every 3rd kept"),
            "{:?}",
            read.warnings
        );
        let ply = read_point_cloud(&binary_ply(&POINTS, true), "a.ply", 1.0, 2).unwrap();
        assert_eq!(ply.points, vec![POINTS[0], POINTS[2]]);
        assert_eq!(thinning_step(10, 10), 1);
        assert_eq!(thinning_step(11, 10), 2);
        assert_eq!(ordinal(2), "2nd");
        assert_eq!(ordinal(11), "11th");
    }

    #[test]
    fn paths_by_extension() {
        assert!(is_point_cloud_path("/scans/part.PLY"));
        assert!(is_point_cloud_path("part.xyz"));
        assert!(is_point_cloud_path("part.csv"));
        assert!(!is_point_cloud_path("part.stl"));
    }

    /// mitcad#3363: a file read from its path is streamed in batches,
    /// whatever its size: thinned while it is read, the progress told as
    /// the bytes go by, and a cancel stops it.
    #[test]
    fn a_file_is_streamed_from_its_path_with_progress_and_cancel() {
        let dir = std::env::temp_dir().join(format!("mitcad-cloud-stream-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // More rows than a batch holds: 100 000 rows of 31 bytes.
        let points: Vec<[f64; 3]> = (0..100_000)
            .map(|i| [f64::from(i), f64::from(i % 7), -f64::from(i % 11)])
            .collect();
        let path = dir.join("big.ply");
        std::fs::write(&path, binary_ply(&points, true)).unwrap();
        let mut reports = Vec::new();
        let read = read_cloud_file(
            &CloudFile::Path(path.clone()),
            "big.ply",
            1.0,
            Keep::Most(1000),
            &mut |done, total| {
                reports.push((done, total));
                true
            },
        )
        .unwrap();
        assert_eq!(read.points.len(), 1000);
        assert_eq!(read.step, 100);
        assert_eq!(read.file_points, 100_000);
        assert_eq!(read.points[3], points[300]);
        assert!(read.colored);
        assert!(!reports.is_empty());
        assert!(reports.windows(2).all(|w| w[0].0 <= w[1].0), "{reports:?}");
        assert!(reports.iter().all(|(done, total)| done <= total));
        // Cancelled at the first report.
        let error = read_cloud_file(
            &CloudFile::Path(path.clone()),
            "big.ply",
            1.0,
            Keep::Most(1000),
            &mut |_, _| false,
        )
        .unwrap_err();
        assert_eq!(error, ReadError::Cancelled);
        // Text read from its path: counted, then read, in two passes.
        let text: String = (0..70_000).map(|i| format!("{i} 1 2\n")).collect();
        let path = dir.join("big.xyz");
        std::fs::write(&path, text).unwrap();
        let read = read_cloud_file(
            &CloudFile::Path(path),
            "big.xyz",
            25.4,
            Keep::Most(7),
            &mut |_, _| true,
        )
        .unwrap();
        assert_eq!(read.step, 10_000);
        assert_eq!(read.points[1], [10_000.0 * 25.4, 25.4, 50.8]);
    }

    /// A list in the vertex rows (the row's size changes) is read row by
    /// row, its items passed over.
    #[test]
    fn binary_vertices_with_a_list_property() {
        let mut bytes = b"ply\nformat binary_little_endian 1.0\nelement vertex 2\nproperty float x\nproperty list uchar float extra\nproperty float y\nproperty float z\nend_header\n".to_vec();
        for (p, n) in [([1.0f32, 2.0, 3.0], 2u8), ([4.0, 5.0, 6.0], 0)] {
            bytes.extend_from_slice(&p[0].to_le_bytes());
            bytes.push(n);
            for k in 0..n {
                bytes.extend_from_slice(&f32::from(k).to_le_bytes());
            }
            bytes.extend_from_slice(&p[1].to_le_bytes());
            bytes.extend_from_slice(&p[2].to_le_bytes());
        }
        let read = read_point_cloud(&bytes, "a.ply", 1.0, 10).unwrap();
        assert_eq!(read.points, vec![[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]);
    }
}
