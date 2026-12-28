// SPDX-License-Identifier: MIT
//! The drafting DXF writer (mitcad#4748): a drafting drawing (its header,
//! tables, blocks, model space, the paper spaces of its sheets as layouts
//! and the objects it keeps) as an ASCII DXF file that the reader
//! ([`super::read`]) reads back to the same drawing.
//!
//! What a file brought is written back as it came: its handles and
//! `$HANDSEED`, the header's variables, each entity's and table entry's
//! extended data, extension dictionary, reactors and applications' groups,
//! the entities MitCad does not read and the objects it keeps raw, each by
//! its handle, but for the objects whose owner is gone (an erased entity's
//! extension dictionary and context data, mitcad#5065, `write/orphans.rs`).
//! What MitCad made gets the records a DXF file needs: the
//! tables' own records, the standard line types, application names, the
//! layouts' block records, blocks and `LAYOUT` objects, the dictionaries
//! of groups, styles, images, layouts and scales, and an annotative
//! object's context data.
//!
//! Lengths are written as the drawing has them, in its unit (mitcad#4900);
//! a paper space (paper millimetres in MitCad) in the drawing's unit, as a
//! file has it. Angles are written in degrees that read back to the same
//! radians. Text is UTF-8 for an R2007 or newer file (`$ACADVER` AC1021 on;
//! a drawing without one is written as AC1027), Windows-1252 with
//! `\U+XXXX` for the rest in older ones.
//!
//! A drawing is written in its own version, or in one chosen
//! ([`WriteOptions::version`], mitcad#5131): R2000 to R2018, in that
//! version's form ([`in_version`]); its own `$ACADVER` does not change.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::path::Path;

use mitcad_geom2d::geometry::P2;

use crate::entity::{Entity, EntityKind};
use crate::handle::{Handle, HandleSeed};
use crate::header::HeaderVar;
use crate::raw::{RawGroup, RawObject};
use crate::space::Drafting;
use crate::tables::DxfValue;

use super::read::{ACTIVE_PAPER, layout_tab};
use crate::transform::Similarity;
use crate::turn::Turn;
use crate::ucs::{UcsSet, UcsState};

// Annotative objects' extended data and context data (mitcad#4901).
mod annotative;
// The `DIMENSION` and `ARC_DIMENSION` groups (mitcad#4745 plugs in).
mod dimension;
// Entities.
mod entities;
// Hatches (mitcad#4746).
mod hatch;
// Leaders, multileaders and tables (mitcad#4744).
mod mleader;
// The OBJECTS section.
mod objects;
// The TABLES section.
mod tables;
// The `*D` blocks of dimensions without one (mitcad#4745).
mod dimension_blocks;
// Objects whose owner is gone: an erased entity's extension dictionary
// and context data (mitcad#5065).
mod orphans;
// A file's layouts whose sheets are gone (mitcad#5105).
mod gone_layouts;
// MitCad's constraints as records of a dictionary of its own (mitcad#5117).
mod constraints;
// The versions written and a drawing in a version's form (mitcad#5131).
mod versions;
// Kept objects without their kind's subclass groups as proxy objects
// (mitcad#5165).
mod kept_objects;
// Multiline texts' masks and columns in each version's form (mitcad#5222).
mod mtext;

// References' clip boundaries (mitcad#5215).
mod clips;

// Multileaders as leaders with their texts or blocks in R2000 and R2004
// (mitcad#4877).
mod mleader_older;

// The data storage section of R2013 and later: the regions' bodies
// (mitcad#5251, mitcad#5369).
mod data_storage;

pub use dimension::{dimension_groups, dstyle_xdata};
pub use versions::{DxfVersion, LeftOut, in_version, nearest_index, regions_left_out};
// Write Block: a block, objects or the drawing with what they use
// (mitcad#5223).
mod wblock;
pub use wblock::{WblockPaths, WblockSource, wblock_drawing, write_wblock};

/// How a drawing is written: its layouts' names and model space
/// viewports, from the sheets that show them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WriteOptions {
    /// The layouts in tab order, by the key of their paper space; a paper
    /// space without one is written under its key, after them.
    pub layouts: Vec<LayoutOut>,
    /// The layouts are all of the drawing's sheets (mitcad#5105): a layout
    /// of the file without a sheet is left out (its `LAYOUT` object and
    /// dictionary entry, block record, block and what they own), the first
    /// layout takes the block `*Paper_Space` when its layout is gone, and
    /// the tab orders (DXF 71) are the layouts' places, 1, 2, …; a paper
    /// space no layout names is not written. False: the file's other
    /// layouts and paper spaces are written as they were, and a new layout
    /// gets a tab after the file's.
    pub complete: bool,
    /// The version written (mitcad#5131), in its form ([`in_version`]);
    /// None writes the drawing's own (`$ACADVER`, else [`NEW_VERSION`]),
    /// nothing changed to fit it.
    pub version: Option<DxfVersion>,
}

/// A sheet as a layout.
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutOut {
    /// Its paper space's key (`Drafting::papers`).
    pub key: String,
    /// The layout's name (the sheet's).
    pub name: String,
    /// Its model space viewports, in order: written over the paper
    /// space's plain `VIEWPORT`s ([`super::plain_viewport`]), one each,
    /// the rest after them, a plain one left over left out; None to write
    /// the paper space's viewports as they are.
    pub viewports: Option<Vec<ViewportOut>>,
    /// The sheet's size as the layout's paper and limits (mitcad#5032):
    /// a new layout's, or written over a file's layout's; None keeps a
    /// file's layout's plot settings as they are (a new layout's paper is
    /// then 420 by 297).
    pub paper: Option<PaperOut>,
}

/// A sheet's size as its layout's paper (mitcad#5032).
#[derive(Clone, Debug, PartialEq)]
pub struct PaperOut {
    /// The sheet's width and height, millimeters, as it lies.
    pub width: f64,
    pub height: f64,
    /// Its standard size's name (`A2`, `ANSI_B`), which names the paper
    /// (DXF 4, `ISO_A2_(594.00_x_420.00_MM)`); empty for a size of its
    /// own, whose paper has no name.
    pub standard: String,
    /// An inch size: a new layout is plotted in inches (DXF 72 0).
    pub inches: bool,
}

/// A model space viewport of a sheet, in the paper space's coordinates
/// (paper millimetres) and the model space's (the drawing's unit).
#[derive(Clone, Debug, PartialEq)]
pub struct ViewportOut {
    pub center: P2,
    pub width: f64,
    pub height: f64,
    /// The model space's point in its middle; written from the view target
    /// its `VIEWPORT` has (mitcad#6841).
    pub view_center: P2,
    pub view_height: f64,
    pub frozen_layers: Vec<Handle>,
    /// Its own UCS (mitcad#4902), when it has one.
    pub ucs: Option<UcsSet>,
    /// The layer its `VIEWPORT` is written on (mitcad#5813: a frame hidden
    /// on the sheet goes on `Defpoints`, which is not plotted); None keeps
    /// the paper space's `VIEWPORT`'s, a new one's `0`.
    pub layer: Option<Handle>,
    /// How far the model is turned in it (mitcad#6837); its size, view
    /// center and view height are the turned view's
    /// ([`ViewportOut::turned`]).
    pub twist: Turn,
    /// A detail view's (mitcad#6960): clipped to the circle its square
    /// frame holds. It is written as a new `VIEWPORT` after the others,
    /// never over one of the paper space, with the `CIRCLE` that clips it
    /// (DXF 340 and bit 65536 of 90) on its layer.
    pub round: bool,
}

/// The DXF version a drawing without `$ACADVER` is written as.
pub const NEW_VERSION: &str = "AC1027";

/// Writes a drawing as DXF text (its characters, before the file's
/// encoding: [`write_bytes`]), in the version chosen in its form.
pub fn write(d: &Drafting, options: &WriteOptions) -> String {
    let version = written_version(d, options);
    match options.version {
        Some(_) => {
            let (formed, _) = in_version(d, &version);
            W::new(&formed, options, version).document()
        }
        None => W::new(d, options, version).document(),
    }
}

/// Writes a drawing as the bytes of a DXF file: UTF-8 for R2007 and newer,
/// Windows-1252 with `\U+XXXX` escapes for older versions.
pub fn write_bytes(d: &Drafting, options: &WriteOptions) -> Vec<u8> {
    let text = write(d, options);
    encode(&text, utf8_version(&written_version(d, options)))
}

/// The `$ACADVER` a drawing is written in: the version chosen, else its
/// own ([`version`]).
pub fn written_version(d: &Drafting, options: &WriteOptions) -> String {
    options
        .version
        .map_or_else(|| version(d), |v| v.code().to_string())
}

/// Writes a drawing to a DXF file.
pub fn write_file(
    d: &Drafting,
    options: &WriteOptions,
    path: impl AsRef<Path>,
) -> Result<(), String> {
    let path = path.as_ref();
    std::fs::write(path, write_bytes(d, options)).map_err(|e| format!("{}: {e}", path.display()))
}

/// A block definition as a drawing of its own (write block): its
/// entities in the model space, moved so that its base point is the
/// origin, with the entries, blocks and styles they use (mitcad#5223,
/// [`wblock`]).
pub fn block_drawing(d: &Drafting, block: Handle) -> Result<Drafting, String> {
    wblock_drawing(d, &WblockSource::Block(block), &WblockPaths::default())
}

/// Writes a block definition to a DXF file of its own (write block).
pub fn write_block(d: &Drafting, block: Handle) -> Result<Vec<u8>, String> {
    write_block_in(d, block, None).map(|(bytes, _)| bytes)
}

/// Writes a block definition to a DXF file of its own in a version
/// chosen (mitcad#5131; None: the drawing's own), with what its form
/// left out.
pub fn write_block_in(
    d: &Drafting,
    block: Handle,
    version: Option<DxfVersion>,
) -> Result<(Vec<u8>, LeftOut), String> {
    write_wblock(
        d,
        &WblockSource::Block(block),
        &WblockPaths::default(),
        version,
    )
}

/// The drawing's `$ACADVER`, or [`NEW_VERSION`].
pub fn version(d: &Drafting) -> String {
    d.header
        .other("$ACADVER")
        .and_then(|v| v.groups.iter().find(|g| g.0 == 1))
        .map(|g| g.1.trim().to_ascii_uppercase())
        .filter(|v| v.starts_with("AC"))
        .unwrap_or_else(|| NEW_VERSION.to_string())
}

/// A file's class as the version written lays it out: with its instance
/// count (DXF 91, after its flags, 90) where the version has one
/// (`counted`), without one where it has none.
fn class_in_version(class: &[RawGroup], counted: bool) -> Vec<RawGroup> {
    let has = class.iter().any(|g| g.0 == 91);
    if counted == has {
        return class.to_vec();
    }
    if !counted {
        return class.iter().filter(|g| g.0 != 91).cloned().collect();
    }
    let mut out = class.to_vec();
    let at = out
        .iter()
        .position(|g| g.0 == 90)
        .map(|i| i + 1)
        .or_else(|| out.iter().position(|g| g.0 == 280))
        .unwrap_or(out.len());
    out.insert(at, RawGroup(91, "0".to_owned()));
    out
}

/// A class with its was-a-proxy (280) and is-an-entity (281) flags, which
/// a strict reader needs after its counts (DWG TrueView: "Group 280
/// (was-a-zombie-flag) expected"): those a file lacked written as 0, or as
/// an entity for a kind of entity the writer knows.
fn class_complete(mut class: Vec<RawGroup>) -> Vec<RawGroup> {
    if !class.iter().any(|g| g.0 == 280) {
        class.push(RawGroup(280, "0".to_owned()));
    }
    if !class.iter().any(|g| g.0 == 281) {
        let entity = first(&class, 1)
            .and_then(|name| class_of(&name.trim().to_ascii_uppercase()))
            .is_some_and(|(_, entity)| entity);
        class.push(RawGroup(281, i32::from(entity).to_string()));
    }
    class
}

/// Whether a version's text is UTF-8 (R2007, AC1021, and newer).
fn utf8_version(version: &str) -> bool {
    version >= "AC1021"
}

/// The application of the annotative decomposition: the extended data
/// the format's own program gives the layers (`Dim @ 48`) and objects it
/// makes when it saves annotative objects in a format without them, so
/// that it can take them away again when it opens the drawing. MitCad
/// keeps those layers and objects as the drawing's own, so the mark is
/// not written (mitcad#5154): a strict reader opening a file of R2000 to
/// R2013 with such a layer stops at an errors prompt, though the drawing
/// opens without the mark, and R2018 too.
const DECOMPOSITION_APP: &str = "AcadAnnotativeDecomposition";

/// Whether an application's extended data is written: not the annotative
/// decomposition's ([`DECOMPOSITION_APP`]).
fn written_app(app: &str) -> bool {
    !app.trim().eq_ignore_ascii_case(DECOMPOSITION_APP)
}

/// A raw record's groups without the annotative decomposition's extended
/// data ([`DECOMPOSITION_APP`]): its 1001 and the groups after it (1000
/// on), up to the next application's 1001.
fn without_decomposition(groups: &[RawGroup]) -> Cow<'_, [RawGroup]> {
    if !groups.iter().any(|g| g.0 == 1001 && !written_app(&g.1)) {
        return Cow::Borrowed(groups);
    }
    let mut out = Vec::with_capacity(groups.len());
    let mut skipping = false;
    for g in groups {
        if g.0 == 1001 {
            skipping = !written_app(&g.1);
        } else if g.0 < 1000 {
            skipping = false;
        }
        if !skipping {
            out.push(g.clone());
        }
    }
    Cow::Owned(out)
}

/// The bytes of the text: UTF-8, or Windows-1252 with `\U+XXXX` for the
/// characters it lacks.
fn encode(text: &str, utf8: bool) -> Vec<u8> {
    if utf8 || text.is_ascii() {
        return text.as_bytes().to_vec();
    }
    let mut out = Vec::with_capacity(text.len());
    for c in text.chars() {
        match cp1252(c) {
            Some(b) => out.push(b),
            None => {
                let code = c as u32;
                let escape = if code <= 0xFFFF {
                    format!("\\U+{code:04X}")
                } else {
                    "?".to_string()
                };
                out.extend_from_slice(escape.as_bytes());
            }
        }
    }
    out
}

/// A character's byte in Windows-1252.
fn cp1252(c: char) -> Option<u8> {
    const HIGH: [char; 32] = [
        '\u{20AC}', '\u{81}', '\u{201A}', '\u{192}', '\u{201E}', '\u{2026}', '\u{2020}',
        '\u{2021}', '\u{2C6}', '\u{2030}', '\u{160}', '\u{2039}', '\u{152}', '\u{8D}', '\u{17D}',
        '\u{8F}', '\u{90}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}',
        '\u{2014}', '\u{2DC}', '\u{2122}', '\u{161}', '\u{203A}', '\u{153}', '\u{9D}', '\u{17E}',
        '\u{178}',
    ];
    let code = c as u32;
    if code < 0x80 || (0xA0..=0xFF).contains(&code) {
        return u8::try_from(code).ok();
    }
    HIGH.iter()
        .position(|h| *h == c)
        .and_then(|i| u8::try_from(0x80 + i).ok())
}

// --- Groups ---------------------------------------------------------------------

/// A real number as Rust writes it (it reads back to the same value),
/// with a decimal point.
pub(crate) fn real(value: f64) -> String {
    if !value.is_finite() {
        return "0.0".to_string();
    }
    let text = format!("{value}");
    if text.contains('.') || text.contains('e') {
        text
    } else {
        text + ".0"
    }
}

/// Degrees that read back (`to_radians`) to exactly these radians, when a
/// few steps from the nearest do.
pub(crate) fn degrees(radians: f64) -> f64 {
    exact(radians, radians.to_degrees(), |d| d.to_radians())
}

/// The value near `guess` that `back` maps to `target` exactly, searched
/// a few steps of the last digit each way; `guess` when none does.
pub(crate) fn exact(target: f64, guess: f64, back: impl Fn(f64) -> f64) -> f64 {
    if !guess.is_finite() || back(guess) == target {
        return guess;
    }
    let (mut lo, mut hi) = (guess, guess);
    for _ in 0..16 {
        lo = lo.next_down();
        hi = hi.next_up();
        if back(lo) == target {
            return lo;
        }
        if back(hi) == target {
            return hi;
        }
    }
    guess
}

pub(crate) fn g(code: i32, value: impl Into<String>) -> RawGroup {
    RawGroup(code, value.into())
}

pub(crate) fn gi(code: i32, value: i64) -> RawGroup {
    RawGroup(code, value.to_string())
}

pub(crate) fn gr(code: i32, value: f64) -> RawGroup {
    RawGroup(code, real(value))
}

/// An angle in degrees from radians.
pub(crate) fn ga(code: i32, radians: f64) -> RawGroup {
    gr(code, degrees(radians))
}

pub(crate) fn gh(code: i32, h: Handle) -> RawGroup {
    RawGroup(code, h.hex())
}

/// A point's x, y and z (0) groups.
pub(crate) fn gp(out: &mut Vec<RawGroup>, code: i32, p: P2) {
    out.push(gr(code, p[0]));
    out.push(gr(code + 10, p[1]));
    out.push(gr(code + 20, 0.0));
}

/// A point's x and y groups.
pub(crate) fn gp2(out: &mut Vec<RawGroup>, code: i32, p: P2) {
    out.push(gr(code, p[0]));
    out.push(gr(code + 10, p[1]));
}

pub(crate) fn dxf_value_text(v: &DxfValue) -> String {
    match v {
        DxfValue::Int(i) => i.to_string(),
        DxfValue::Real(r) => real(*r),
        DxfValue::Text(t) => t.clone(),
    }
}

/// A text in pieces of at most 250 bytes, none ending in white space (a
/// reader trims it), none cut inside a character and none ending in a
/// caret (`^I` and `^ ` stay in one piece, [`caret_safe`]).
pub(crate) fn chunks(text: &str) -> Vec<&str> {
    const MAX: usize = 250;
    let mut out = Vec::new();
    let mut rest = text;
    while rest.len() > MAX {
        let mut cut = MAX;
        while cut > 0
            && (!rest.is_char_boundary(cut)
                || rest[..cut].ends_with(char::is_whitespace)
                || rest[..cut].ends_with('^'))
        {
            cut -= 1;
        }
        if cut == 0 {
            // White space only: the whole rest in one piece.
            break;
        }
        out.push(&rest[..cut]);
        rest = &rest[cut..];
    }
    out.push(rest);
    out
}

/// A text in DXF's caret notation (mitcad#5312). A reader of the notation
/// takes `^` and the letter after it (`@` to `_`, or `?`) for a control
/// character (`^I` a tab, as a multiline text's codes keep it) and `^ `
/// for the caret itself; a caret before anything else, as a tolerance
/// stack's divider (`\S+0.1^-0.1;`), is written `^ `, so that the reader
/// takes the caret and not a character of its own making.
pub(crate) fn caret_safe(text: &str) -> Cow<'_, str> {
    let bytes = text.as_bytes();
    let bare =
        |i: usize| bytes[i] == b'^' && !matches!(bytes.get(i + 1), Some(b'@'..=b'_' | b'?' | b' '));
    if !(0..bytes.len()).any(bare) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() + 4);
    for (i, c) in text.char_indices() {
        out.push(c);
        if bare(i) {
            out.push(' ');
        }
    }
    Cow::Owned(out)
}

/// A dictionary's entries: DXF 3 a name, then 350 or 360 its object.
pub(crate) fn dict_entries(groups: &[RawGroup]) -> Vec<(String, Handle)> {
    let mut out = Vec::new();
    let mut name: Option<&str> = None;
    for g in groups {
        match g.0 {
            3 => name = Some(g.1.as_str()),
            350 | 360 => {
                if let (Some(n), Some(h)) = (name.take(), Handle::parse_hex(&g.1)) {
                    out.push((n.to_string(), h));
                }
            }
            _ => {}
        }
    }
    out
}

/// The first value of a code.
pub(crate) fn first(groups: &[RawGroup], code: i32) -> Option<&str> {
    groups.iter().find(|g| g.0 == code).map(|g| g.1.as_str())
}

/// The table names in the order of a file's TABLES section.
const TABLES: [&str; 9] = [
    "VPORT",
    "LTYPE",
    "LAYER",
    "STYLE",
    "VIEW",
    "UCS",
    "APPID",
    "DIMSTYLE",
    "BLOCK_RECORD",
];

/// A layout as it is written: its paper space, block record, block and
/// `LAYOUT` object.
#[derive(Clone, Debug)]
struct Layout {
    key: String,
    /// Its name: the sheet's, else the key.
    name: String,
    /// Whether the name is a sheet's (a layout of the file is renamed to
    /// it).
    named: bool,
    /// The block's name (`*Paper_Space`, `*Paper_Space0`, …).
    block_name: String,
    /// A layout of the file: its block's name in the file, which
    /// `block_name` replaces when it takes `*Paper_Space` (mitcad#5105).
    file_block: String,
    record: Handle,
    /// A layout of the file: its records are the raw objects'.
    raw: bool,
    /// The block's and its end's handles (made for a new layout).
    begin: Handle,
    end: Handle,
    /// Its `LAYOUT` object (the record's 340; made for a new layout).
    layout: Handle,
    /// A new layout's tab order, after the file's layouts' (mitcad#5084);
    /// a file's layout keeps its `LAYOUT` object's (0). Written with the
    /// sheets ([`WriteOptions::complete`]), every layout's is its place
    /// among them (mitcad#5105).
    tab: usize,
    viewports: Option<Vec<ViewportOut>>,
    /// The sheet's size as its paper (mitcad#5032).
    paper: Option<PaperOut>,
}

/// A record the writer makes for the OBJECTS section.
#[derive(Clone, Debug)]
struct Made {
    kind: String,
    handle: Handle,
    groups: Vec<RawGroup>,
}

pub(crate) struct W<'a> {
    d: &'a Drafting,
    options: &'a WriteOptions,
    /// The `$ACADVER` written ([`written_version`]).
    version: String,
    seed: HandleSeed,
    out: String,
    /// Paper millimetres to the drawing's unit (a paper space is written
    /// in the drawing's unit, as a file has it).
    paper_scale: f64,
    /// The raw objects by where they go.
    heads: HashMap<String, &'a RawObject>,
    records: HashMap<String, Vec<&'a RawObject>>,
    layout_blocks: Vec<&'a RawObject>,
    objects: Vec<&'a RawObject>,
    /// The table heads' handles (the file's or new).
    head_handles: HashMap<String, Handle>,
    model_record: Handle,
    /// A new `*Model_Space` block's handles (begin, end), when the file
    /// has none.
    model_block: Option<(Handle, Handle)>,
    /// A new model layout's `LAYOUT` object, with a new `*Model_Space`.
    model_layout: Handle,
    layouts: Vec<Layout>,
    /// The root dictionary: the file's, or a new one.
    root: Handle,
    root_raw: bool,
    /// The root's named dictionaries: (name, handle, made here).
    named: Vec<(String, Handle, bool)>,
    /// Objects the writer makes (dictionaries, layouts, scales, context
    /// data).
    made: Vec<Made>,
    /// Entries added to dictionaries (the file's or made), by dictionary.
    dict_adds: HashMap<Handle, Vec<(String, Handle)>>,
    /// Raw objects left out (representations no longer there, objects
    /// whose owner is gone).
    dropped: HashSet<Handle>,
    /// The drawing's handles, when it has a block's draw order (its
    /// erased entities are left out of it, mitcad#6406).
    drawn: HashSet<Handle>,
    /// What is set in kept context data objects.
    context_patches: HashMap<Handle, annotative::ContextPatch>,
    /// Layouts of the file renamed, by their `LAYOUT` objects.
    layout_names: HashMap<Handle, String>,
    /// Layouts of the file given their sheet's size, by their `LAYOUT`
    /// objects (mitcad#5032).
    layout_papers: HashMap<Handle, PaperOut>,
    /// Layouts of the file given a new tab order, by their `LAYOUT`
    /// objects (mitcad#5105).
    layout_tabs: HashMap<Handle, usize>,
    /// Layouts given their sheet's plot settings (its plot style table,
    /// plot styles, line weights and display, mitcad#5225), by their
    /// `LAYOUT` objects.
    layout_plots: HashMap<Handle, crate::plot::PlotSettings>,
    /// Block records of the file renamed (a layout's taking
    /// `*Paper_Space`, mitcad#5105), by their handles.
    record_renames: HashMap<Handle, String>,
    /// Extension dictionaries made for entities, by entity.
    new_xdicts: HashMap<Handle, Handle>,
    /// The `SCALE` objects by scale factor (as bits of the factor).
    scale_objects: Vec<(f64, Handle)>,
    /// The applications of the extended data written, by upper-case name.
    apps: BTreeMap<String, String>,
    /// The entity and object kinds written, for their classes.
    kinds: BTreeSet<String>,
    /// The blocks made for dimensions without one, and which is whose.
    dim_blocks: Vec<dimension_blocks::DimBlock>,
    dim_block_of: HashMap<dimension_blocks::DimBlockKey, usize>,
    /// The default of the plot style name dictionary, which each layer
    /// without a plot style of its own names (DXF 390, mitcad#5033).
    plot_style: Handle,
    /// The file's `DICTIONARYVAR`s of the header's variables kept in the
    /// variable dictionary, with their values now (mitcad#5033).
    var_values: HashMap<Handle, String>,
    /// The `IMAGEDEF_REACTOR`s made for images without one of the file
    /// (mitcad#5219): image → (reactor, image definition).
    image_reactors: HashMap<Handle, (Handle, Handle)>,
    /// The bodies for the data storage section (R2013 on, mitcad#5251),
    /// by their entities' handles.
    asm_data: BTreeMap<Handle, Vec<u8>>,
    /// The multiline text being written with its linked column texts
    /// (R2007 to R2013, mitcad#5249): its handle and theirs.
    linking: Option<(Handle, Vec<Handle>)>,
}

impl<'a> W<'a> {
    fn new(d: &'a Drafting, options: &'a WriteOptions, version: String) -> W<'a> {
        let mut w = W {
            d,
            options,
            version,
            seed: d.seed,
            out: String::new(),
            paper_scale: d
                .header
                .units
                .mm_per_unit()
                .filter(|m| *m > 0.0)
                .map_or(1.0, |m| 1.0 / m),
            heads: HashMap::new(),
            records: HashMap::new(),
            layout_blocks: Vec::new(),
            objects: Vec::new(),
            head_handles: HashMap::new(),
            model_record: Handle::NONE,
            model_block: None,
            model_layout: Handle::NONE,
            layouts: Vec::new(),
            root: Handle::NONE,
            root_raw: false,
            named: Vec::new(),
            made: Vec::new(),
            dict_adds: HashMap::new(),
            dropped: HashSet::new(),
            drawn: HashSet::new(),
            context_patches: HashMap::new(),
            layout_names: HashMap::new(),
            layout_papers: HashMap::new(),
            layout_tabs: HashMap::new(),
            layout_plots: HashMap::new(),
            record_renames: HashMap::new(),
            new_xdicts: HashMap::new(),
            scale_objects: Vec::new(),
            apps: BTreeMap::new(),
            kinds: BTreeSet::new(),
            dim_blocks: Vec::new(),
            dim_block_of: HashMap::new(),
            plot_style: Handle::NONE,
            var_values: HashMap::new(),
            image_reactors: HashMap::new(),
            asm_data: BTreeMap::new(),
            linking: None,
        };
        w.sort_raw();
        w.plan_orphans();
        w.plan_stale_groups();
        w.plan_gone_layouts();
        w.plan_layouts();
        w.plan_dictionaries();
        w.plan_dimension_blocks();
        w.plan_annotative();
        w.plan_constraints();
        w.plan_clips();
        w
    }

    /// A new handle.
    fn handle(&mut self) -> Handle {
        self.seed.next_handle()
    }

    fn pair(&mut self, code: i32, value: &str) {
        if value.contains(['\n', '\r']) {
            let flat = value.replace(['\n', '\r'], " ");
            let _ = writeln!(self.out, "{code:>3}\n{flat}");
        } else {
            let _ = writeln!(self.out, "{code:>3}\n{value}");
        }
    }

    fn groups(&mut self, groups: &[RawGroup]) {
        for gr in groups {
            self.pair(gr.0, &gr.1);
        }
    }

    /// A record: its kind, then its groups.
    fn record(&mut self, kind: &str, groups: &[RawGroup]) {
        self.pair(0, kind);
        self.groups(groups);
    }

    /// A raw object as the file had it: its kind, its handle (after a
    /// table's name), its groups.
    fn raw(&mut self, o: &RawObject) {
        let code = if o.kind == "DIMSTYLE" { 105 } else { 5 };
        self.pair(0, &o.kind);
        let mut rest: &[RawGroup] = &o.groups;
        if o.kind == "TABLE"
            && let Some(name) = rest.first().filter(|g| g.0 == 2)
        {
            self.pair(2, &name.1);
            rest = &rest[1..];
        }
        self.pair(code, &o.handle.hex());
        let rest = without_decomposition(rest);
        let framed = self.framed(&rest);
        self.groups(&framed);
    }

    /// An object's groups with the version of its stored bytes' frame
    /// named in its `{MITCAD_DWG` group (1, an `$ACADVER`) when the file
    /// is written in another version (mitcad#5230): the drawing's own
    /// version, or R2010 for one made in MitCad, unless the group names
    /// one already. A drawing read back from the file reads its dynamic
    /// blocks' nodes in that frame.
    fn framed<'g>(&self, groups: &'g [RawGroup]) -> Cow<'g, [RawGroup]> {
        let Some(at) = groups
            .iter()
            .position(|g| g.0 == 102 && g.1.trim() == "{MITCAD_DWG")
        else {
            return Cow::Borrowed(groups);
        };
        let tagged = groups[at + 1..]
            .iter()
            .take_while(|g| g.0 != 102)
            .any(|g| g.0 == 1);
        let frame = crate::dynamic::frame_version(self.d);
        let written = mitcad_dwg::Version::from_id(&self.version);
        if tagged || written == Some(frame) {
            return Cow::Borrowed(groups);
        }
        let mut out = groups.to_vec();
        out.insert(at + 1, RawGroup::new(1, frame.id()));
        Cow::Owned(out)
    }

    fn section(&mut self, name: &str) {
        self.pair(0, "SECTION");
        self.pair(2, name);
    }

    fn end_section(&mut self) {
        self.pair(0, "ENDSEC");
    }

    /// Notes an application's extended data.
    fn app(&mut self, name: &str) {
        let name = name.trim();
        if !name.is_empty() {
            self.apps
                .entry(name.to_ascii_uppercase())
                .or_insert_with(|| name.to_string());
        }
    }

    // --- Plans ----------------------------------------------------------------------

    /// The raw objects by section: the tables' records, the layouts'
    /// blocks, the objects.
    fn sort_raw(&mut self) {
        let d = self.d;
        for o in d.objects.iter() {
            let o: &'a RawObject = o;
            match o.kind.as_str() {
                "TABLE" => {
                    let name = first(&o.groups, 2)
                        .unwrap_or_default()
                        .trim()
                        .to_ascii_uppercase();
                    self.heads.entry(name).or_insert(o);
                }
                "BLOCK" | "ENDBLK" => self.layout_blocks.push(o),
                kind if TABLES.contains(&kind) => {
                    self.records.entry(kind.to_string()).or_default().push(o)
                }
                _ => self.objects.push(o),
            }
        }
        for name in TABLES {
            let h = match self.heads.get(name) {
                Some(o) => o.handle,
                None => self.handle(),
            };
            self.head_handles.insert(name.to_string(), h);
        }
    }

    /// A raw block record of this name, if the file has one.
    fn raw_record(&self, name: &str) -> Option<&'a RawObject> {
        self.records.get("BLOCK_RECORD").and_then(|records| {
            records
                .iter()
                .find(|r| first(&r.groups, 2).is_some_and(|n| n.trim().eq_ignore_ascii_case(name)))
                .copied()
        })
    }

    /// The model space's block record and the layouts: the sheets' in tab
    /// order, the other paper spaces after them (none written with the
    /// sheets, [`WriteOptions::complete`]); a layout of the file keeps its
    /// records, a new one gets a block of its own.
    fn plan_layouts(&mut self) {
        let d = self.d;
        let options = self.options;
        self.model_record = match self
            .raw_record("*Model_Space")
            .or_else(|| self.raw_record("$MODEL_SPACE"))
        {
            Some(r) => r.handle,
            None => {
                let record = self.handle();
                let begin = self.handle();
                let end = self.handle();
                self.model_block = Some((begin, end));
                self.model_layout = self.handle();
                record
            }
        };
        type Key = (
            String,
            Option<String>,
            Option<Vec<ViewportOut>>,
            Option<PaperOut>,
        );
        let mut keys: Vec<Key> = Vec::new();
        for l in &options.layouts {
            if !keys.iter().any(|k| k.0 == l.key) {
                keys.push((
                    l.key.clone(),
                    Some(l.name.clone()),
                    l.viewports.clone(),
                    l.paper.clone(),
                ));
            }
        }
        // Written with the sheets, their layouts' tabs are their places
        // (mitcad#5105).
        let complete = options.complete;
        let sheets = keys.len();
        if !complete {
            for key in d.papers.keys() {
                if !keys.iter().any(|k| &k.0 == key) {
                    keys.push((key.clone(), None, None, None));
                }
            }
        }
        // The file's active layout, also without entities (its UCS and
        // plot settings stay with it).
        if self.raw_record(ACTIVE_PAPER).is_some()
            && !keys.iter().any(|k| k.0.eq_ignore_ascii_case(ACTIVE_PAPER))
        {
            keys.push((ACTIVE_PAPER.to_string(), None, None, None));
        }
        // A new layout's tab comes after the file's layouts', which keep
        // theirs (mitcad#5084).
        let mut tab = self
            .objects
            .iter()
            .copied()
            .filter(|o| o.kind == "LAYOUT" && !self.dropped.contains(&o.handle))
            .filter_map(layout_tab)
            .max()
            .map_or(0, |t| usize::try_from(t).unwrap_or(0));
        let mut taken: HashSet<String> = HashSet::new();
        if let Some(records) = self.records.get("BLOCK_RECORD") {
            for r in records {
                if let Some(n) = first(&r.groups, 2) {
                    taken.insert(n.trim().to_ascii_lowercase());
                }
            }
        }
        for (i, (key, given, viewports, paper)) in keys.into_iter().enumerate() {
            let named = given.is_some();
            let name = given.unwrap_or_else(|| key.trim_start_matches('*').to_string());
            // Its place among the sheets, when written with them.
            let place = if complete && i < sheets { i + 1 } else { 0 };
            let layout = match self.raw_record(&key) {
                Some(r) if key.to_ascii_lowercase().starts_with("*paper_space") => {
                    let file_block = first(&r.groups, 2).unwrap_or_default().trim().to_string();
                    // The file's `*Paper_Space` was a layout whose sheet is
                    // gone: the first sheet's layout takes its name
                    // (mitcad#5105).
                    let block_name = if complete && !taken.contains("*paper_space") {
                        taken.insert("*paper_space".to_string());
                        self.record_renames
                            .insert(r.handle, ACTIVE_PAPER.to_string());
                        ACTIVE_PAPER.to_string()
                    } else {
                        file_block.clone()
                    };
                    let layout = first(&r.groups, 340)
                        .and_then(Handle::parse_hex)
                        .filter(|h| !h.is_none())
                        .or_else(|| self.layout_naming(r.handle))
                        .unwrap_or(Handle::NONE);
                    Layout {
                        key: key.clone(),
                        name,
                        named,
                        block_name,
                        file_block,
                        record: r.handle,
                        raw: true,
                        begin: Handle::NONE,
                        end: Handle::NONE,
                        layout,
                        // Its `LAYOUT` object's own, or its place.
                        tab: place,
                        viewports,
                        paper,
                    }
                }
                _ => {
                    let block_name = if taken.contains("*paper_space") {
                        (0..)
                            .map(|n| format!("*Paper_Space{n}"))
                            .find(|n| !taken.contains(&n.to_ascii_lowercase()))
                            .expect("the numbers go on")
                    } else {
                        "*Paper_Space".to_string()
                    };
                    taken.insert(block_name.to_ascii_lowercase());
                    tab = if complete { place } else { tab + 1 };
                    Layout {
                        key: key.clone(),
                        name,
                        named,
                        file_block: block_name.clone(),
                        block_name,
                        record: self.handle(),
                        raw: false,
                        begin: self.handle(),
                        end: self.handle(),
                        layout: self.handle(),
                        tab,
                        viewports,
                        paper,
                    }
                }
            };
            self.layouts.push(layout);
        }
        if complete {
            // The sheets' tabs are 1 to their number.
            tab = sheets;
        }
        // A file needs a `*Paper_Space`: an empty one when none is there.
        if !taken.contains("*paper_space") {
            let layout = Layout {
                key: ACTIVE_PAPER.to_string(),
                name: "Layout1".to_string(),
                named: true,
                block_name: "*Paper_Space".to_string(),
                file_block: "*Paper_Space".to_string(),
                record: self.handle(),
                raw: false,
                begin: self.handle(),
                end: self.handle(),
                layout: self.handle(),
                tab: tab + 1,
                viewports: None,
                paper: None,
            };
            self.layouts.push(layout);
        }
    }

    /// The layout written as `*Paper_Space` (its entities go in the
    /// ENTITIES section).
    fn active_layout(&self) -> Option<&Layout> {
        self.layouts
            .iter()
            .find(|l| l.block_name.eq_ignore_ascii_case("*Paper_Space"))
    }

    // --- The document ----------------------------------------------------------------

    fn document(mut self) -> String {
        let blocks = self.blocks_section();
        let entities = self.entities_section();
        let objects = self.objects_section();
        // The bodies of the blocks' and spaces' regions (mitcad#5251).
        let data_storage = self.data_storage_section();
        let tables = self.tables_section();
        let classes = self.classes_section();
        let header = self.header_section();
        let mut out = header;
        for part in [classes, tables, blocks, entities, objects, data_storage] {
            out.push_str(&part);
        }
        out.push_str("  0\nEOF\n");
        out
    }

    fn take(&mut self) -> String {
        std::mem::take(&mut self.out)
    }

    /// The HEADER section: `$ACADVER` and `$HANDSEED` first, the header's
    /// variables ([`crate::header::Header::to_dxf`]), the current layer
    /// and styles, and the paper space's UCS (`$PUCS*`, mitcad#4902).
    fn header_section(&mut self) -> String {
        let d = self.d;
        self.section("HEADER");
        let version = self.version.clone();
        self.pair(9, "$ACADVER");
        self.pair(1, &version);
        self.pair(9, "$HANDSEED");
        let seed = self.seed.peek().hex();
        self.pair(5, &seed);
        let paper_ucs = self
            .active_layout()
            .and_then(|l| d.header.ucs.papers.get(&l.key))
            .map(|p| p.current.clone());
        let mut vars: Vec<HeaderVar> = d.header.to_dxf();
        if let Some(set) = &paper_ucs {
            vars.retain(|v| !v.name.to_ascii_uppercase().starts_with("$PUCS"));
            vars.extend(paper_ucs_vars(set));
        }
        let tables = &d.tables;
        let names = [
            (
                "$CLAYER",
                8,
                tables
                    .layers
                    .get(tables.current_layer)
                    .map(|l| l.name.clone()),
            ),
            (
                "$TEXTSTYLE",
                7,
                tables
                    .text_styles
                    .get(tables.current_text_style)
                    .map(|s| s.name.clone()),
            ),
            (
                "$DIMSTYLE",
                2,
                tables
                    .dim_styles
                    .get(tables.current_dim_style)
                    .map(|s| s.name.clone()),
            ),
        ];
        for v in &vars {
            let name = v.name.to_ascii_uppercase();
            // `$CANNOSCALE` and `$MSLTSCALE` are no header variables to a
            // strict reader: they go in the variable dictionary
            // ([`objects`], mitcad#5033).
            if matches!(
                name.as_str(),
                "$ACADVER"
                    | "$HANDSEED"
                    | "$CLAYER"
                    | "$TEXTSTYLE"
                    | "$DIMSTYLE"
                    | "$CANNOSCALE"
                    | "$MSLTSCALE"
            ) {
                continue;
            }
            self.pair(9, &v.name);
            self.groups(&v.groups);
        }
        for (name, code, value) in names {
            if let Some(value) = value {
                self.pair(9, name);
                self.pair(code, &value);
            }
        }
        self.end_section();
        self.take()
    }

    /// The CLASSES section: the file's classes, and one for each kind of
    /// class written that has none.
    fn classes_section(&mut self) -> String {
        let d = self.d;
        self.section("CLASSES");
        // R2004 (AC1018) and newer: each class's instance count (DXF 91),
        // without which a strict reader refuses the file (mitcad#5033);
        // older versions have none, and a strict reader refuses one there.
        let counted = self.version.as_str() >= "AC1018";
        let mut have: HashSet<String> = HashSet::new();
        for class in &d.tables.classes {
            if let Some(name) = first(class, 1) {
                have.insert(name.trim().to_ascii_uppercase());
            }
            self.record("CLASS", &class_complete(class_in_version(class, counted)));
        }
        // The classes of kept objects written as proxy objects that the
        // file lacks, numbered from its own on (mitcad#5165).
        self.proxy_class_records(counted, &mut have);
        let kinds: Vec<String> = self.kinds.iter().cloned().collect();
        for kind in kinds {
            let Some((cpp, entity)) = class_of(&kind) else {
                continue;
            };
            if have.contains(&kind) {
                continue;
            }
            let mut groups = vec![
                g(1, kind.clone()),
                g(2, cpp),
                g(3, "ObjectDBX Classes"),
                gi(90, if entity { 1025 } else { 1153 }),
            ];
            if counted {
                groups.push(gi(91, 0));
            }
            groups.extend([gi(280, 0), gi(281, i64::from(entity))]);
            self.record("CLASS", &groups);
        }
        self.end_section();
        self.take()
    }

    /// The BLOCKS section: the layouts' blocks (a paper space's entities
    /// in its block, but the active one's), then the drawing's blocks.
    fn blocks_section(&mut self) -> String {
        let d = self.d;
        self.section("BLOCKS");
        // The file's layout blocks, each with its end.
        let blocks: Vec<&'a RawObject> = self.layout_blocks.clone();
        let mut i = 0;
        while i < blocks.len() {
            let begin = blocks[i];
            i += 1;
            if begin.kind != "BLOCK" {
                self.raw(begin);
                continue;
            }
            let name = first(&begin.groups, 2)
                .unwrap_or_default()
                .trim()
                .to_string();
            let layout = self
                .layouts
                .iter()
                .find(|l| l.raw && l.file_block.eq_ignore_ascii_case(&name))
                .cloned();
            match layout.as_ref().filter(|l| l.block_name != l.file_block) {
                // A layout that takes `*Paper_Space` (mitcad#5105).
                Some(l) => {
                    let mut renamed = begin.clone();
                    set_names(&mut renamed.groups, &[2, 3], &l.block_name);
                    self.raw(&renamed);
                }
                None => self.raw(begin),
            }
            if let Some(layout) = layout
                && !layout.block_name.eq_ignore_ascii_case("*Paper_Space")
            {
                self.paper_entities(&layout);
            }
            if let Some(end) = blocks.get(i).filter(|o| o.kind == "ENDBLK") {
                self.raw(end);
                i += 1;
            }
        }
        // New layout blocks.
        if let Some((begin, end)) = self.model_block {
            let record = self.model_record;
            self.layout_block(begin, end, record, "*Model_Space", false);
        }
        let layouts: Vec<Layout> = self.layouts.iter().filter(|l| !l.raw).cloned().collect();
        for layout in &layouts {
            self.layout_block(
                layout.begin,
                layout.end,
                layout.record,
                &layout.block_name,
                true,
            );
            if !layout.block_name.eq_ignore_ascii_case("*Paper_Space") {
                self.paper_entities(layout);
            }
            self.layout_block_end(layout.end, layout.record, true);
        }
        // The drawing's blocks.
        for block in d.tables.blocks.iter() {
            let begin = if block.begin.is_none() {
                self.handle()
            } else {
                block.begin
            };
            let end = if block.end.is_none() {
                self.handle()
            } else {
                block.end
            };
            // A block an external reference's drawing brought
            // (`<reference>|<name>`, mitcad#4755).
            let dependent = block.name.contains('|');
            let mut groups = vec![
                gh(330, block.handle),
                g(100, "AcDbEntity"),
                g(8, "0"),
                g(100, "AcDbBlockBegin"),
                g(2, block.name.clone()),
                gi(
                    70,
                    i64::from(block.anonymous)
                        | (i64::from(block.attributes) << 1)
                        | (i64::from(!block.xref_path.is_empty()) << 2)
                        | (i64::from(block.overlay && !block.xref_path.is_empty()) << 3)
                        | if dependent { 48 } else { 0 },
                ),
            ];
            gp(&mut groups, 10, block.base);
            groups.push(g(3, block.name.clone()));
            groups.push(g(1, block.xref_path.clone()));
            if !block.description.is_empty() {
                groups.push(g(4, block.description.clone()));
            }
            self.pair(0, "BLOCK");
            self.pair(5, &begin.hex());
            self.groups(&groups);
            // An external reference's entities, and those of the blocks
            // its drawing brought, are that drawing's, loaded from its
            // file (mitcad#4755): a file holds none of them.
            if block.xref_path.is_empty() && !dependent {
                for e in block.entities.iter() {
                    self.entity(e, block.handle, false);
                }
            }
            self.layout_block_end(end, block.handle, false);
        }
        // The dimensions' blocks made here.
        self.dim_blocks_out();
        self.end_section();
        self.take()
    }

    /// A layout's block begin (its end follows its entities).
    fn layout_block(
        &mut self,
        begin: Handle,
        end: Handle,
        record: Handle,
        name: &str,
        paper: bool,
    ) {
        let mut groups = vec![gh(330, record), g(100, "AcDbEntity")];
        if paper {
            groups.push(gi(67, 1));
        }
        groups.extend([g(8, "0"), g(100, "AcDbBlockBegin"), g(2, name), gi(70, 0)]);
        gp(&mut groups, 10, [0.0, 0.0]);
        groups.push(g(3, name));
        groups.push(g(1, ""));
        self.pair(0, "BLOCK");
        self.pair(5, &begin.hex());
        self.groups(&groups);
        if !paper {
            // The model space's block holds nothing: its entities are in
            // the ENTITIES section.
            self.layout_block_end(end, record, false);
        }
    }

    fn layout_block_end(&mut self, end: Handle, record: Handle, paper: bool) {
        let mut groups = vec![gh(330, record), g(100, "AcDbEntity")];
        if paper {
            groups.push(gi(67, 1));
        }
        groups.extend([g(8, "0"), g(100, "AcDbBlockEnd")]);
        self.pair(0, "ENDBLK");
        self.pair(5, &end.hex());
        self.groups(&groups);
    }

    /// A layout's paper space's entities, in the drawing's unit, its
    /// viewports from its sheet's.
    fn paper_entities(&mut self, layout: &Layout) {
        let d = self.d;
        let Some(store) = d.papers.get(&layout.key) else {
            if let Some(viewports) = &layout.viewports {
                let (round, framed): (Vec<_>, Vec<_>) = viewports.iter().partition(|v| v.round);
                for (i, v) in framed.into_iter().chain(round).enumerate() {
                    self.write_new_viewport(v, 2 + i as u32, layout.record);
                }
            }
            return;
        };
        let scale = self.paper_scale;
        let to_file = Similarity::scaling([0.0, 0.0], scale);
        // The details' are none of the paper space's own (mitcad#6960).
        let (round, framed): (Vec<ViewportOut>, Vec<ViewportOut>) = layout
            .viewports
            .iter()
            .flatten()
            .cloned()
            .partition(|v| v.round);
        let mut viewports = layout.viewports.is_some().then(|| framed.into_iter());
        let mut next_id = 2u32;
        for e in store.iter() {
            if let EntityKind::Viewport(vp) = &e.kind {
                next_id = next_id.max(vp.id.saturating_add(1));
            }
        }
        for e in store.iter() {
            let mut e: Entity = (**e).clone();
            if scale != 1.0 {
                e.transform(&to_file, false);
            }
            if let (Some(given), EntityKind::Viewport(vp)) = (viewports.as_mut(), &mut e.kind)
                && super::plain_viewport(vp)
            {
                // The sheet's viewport in its place, or none when the
                // sheet has fewer.
                match given.next() {
                    Some(v) => {
                        self.set_viewport(vp, &v);
                        // A frame hidden on the sheet (mitcad#5813).
                        if let Some(layer) = v.layer {
                            e.common.layer = layer;
                        }
                    }
                    None => continue,
                }
            }
            self.entity(&e, layout.record, true);
        }
        for v in viewports.into_iter().flatten().chain(round) {
            self.write_new_viewport(&v, next_id, layout.record);
            next_id = next_id.saturating_add(1);
        }
    }

    /// The ENTITIES section: the model space's entities, then the active
    /// layout's.
    fn entities_section(&mut self) -> String {
        let d = self.d;
        self.section("ENTITIES");
        let record = self.model_record;
        for e in d.model.iter() {
            self.entity(e, record, false);
        }
        if let Some(layout) = self.active_layout().cloned() {
            self.paper_entities(&layout);
        }
        self.end_section();
        self.take()
    }
}

/// Sets the groups of these codes to a name (a renamed block or block
/// record).
fn set_names(groups: &mut [RawGroup], codes: &[i32], name: &str) {
    for g in groups.iter_mut().filter(|g| codes.contains(&g.0)) {
        g.1 = name.to_string();
    }
}

/// The `$PUCS*` variables of a paper space's UCS.
fn paper_ucs_vars(set: &UcsSet) -> Vec<HeaderVar> {
    let mut state = UcsState::default();
    state.model.current = set.clone();
    state
        .header_vars(|_| false)
        .into_iter()
        .map(|v| HeaderVar {
            name: v.name.replacen("$UCS", "$PUCS", 1),
            groups: v.groups,
        })
        .collect()
}

/// A paper space's UCS from the header's `$PUCS*` variables, taken out of
/// them; None when there are none or they are not a 2D UCS.
pub(crate) fn take_paper_ucs(others: &mut Vec<HeaderVar>) -> Option<UcsSet> {
    let names = ["$PUCSNAME", "$PUCSORG", "$PUCSXDIR", "$PUCSYDIR"];
    if !others.iter().any(|v| names.contains(&v.name.as_str())) {
        return None;
    }
    let mut state = UcsState::default();
    for v in others.iter().filter(|v| names.contains(&v.name.as_str())) {
        let name = v.name.replacen("$PUCS", "$UCS", 1);
        if !state.read_header_var(&name, &v.groups) {
            return None;
        }
    }
    others.retain(|v| !names.contains(&v.name.as_str()));
    Some(state.model.current)
}

/// A class's C++ name and whether it is an entity, for the kinds that
/// need a class.
fn class_of(kind: &str) -> Option<(&'static str, bool)> {
    Some(match kind {
        "MULTILEADER" => ("AcDbMLeader", true),
        "ACAD_TABLE" => ("AcDbTable", true),
        "IMAGE" => ("AcDbRasterImage", true),
        "WIPEOUT" => ("AcDbWipeout", true),
        "ARC_DIMENSION" => ("AcDbArcDimension", true),
        "IMAGEDEF" => ("AcDbRasterImageDef", false),
        // Images' reactors, the raster variables and PDF underlays
        // (mitcad#5219).
        "IMAGEDEF_REACTOR" => ("AcDbRasterImageDefReactor", false),
        "RASTERVARIABLES" => ("AcDbRasterVariables", false),
        "PDFUNDERLAY" => ("AcDbPdfReference", true),
        "PDFDEFINITION" => ("AcDbPdfDefinition", false),
        "MLEADERSTYLE" => ("AcDbMLeaderStyle", false),
        "TABLESTYLE" => ("AcDbTableStyle", false),
        "SCALE" => ("AcDbScale", false),
        "ACDB_TEXTOBJECTCONTEXTDATA_CLASS" => ("AcDbTextObjectContextData", false),
        "ACDB_MTEXTOBJECTCONTEXTDATA_CLASS" => ("AcDbMTextObjectContextData", false),
        "ACDB_ALDIMOBJECTCONTEXTDATA_CLASS" => ("AcDbAlignedDimensionObjectContextData", false),
        "ACDB_HATCHSCALECONTEXTDATA_CLASS" => ("AcDbHatchScaleContextData", false),
        "ACDB_BLKREFOBJECTCONTEXTDATA_CLASS" => ("AcDbBlkRefObjectContextData", false),
        "ACDB_LEADEROBJECTCONTEXTDATA_CLASS" => ("AcDbLeaderObjectContextData", false),
        "ACDB_MLEADEROBJECTCONTEXTDATA_CLASS" => ("AcDbMLeaderObjectContextData", false),
        "ACDBDICTIONARYWDFLT" => ("AcDbDictionaryWithDefault", false),
        "ACDBPLACEHOLDER" => ("AcDbPlaceHolder", false),
        "DICTIONARYVAR" => ("AcDbDictionaryVar", false),
        "SPATIAL_FILTER" => ("AcDbSpatialFilter", false),
        // mitcad#6406.
        "SORTENTSTABLE" => ("AcDbSortentsTable", false),
        "PLOTSETTINGS" => ("AcDbPlotSettings", false),
        _ => return None,
    })
}
