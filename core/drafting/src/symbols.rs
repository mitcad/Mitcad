// SPDX-License-Identifier: MIT
//! The Symbol Library (mitcad#6225): a symbol is a block kept in a
//! library. Placed in a drawing it is a block of the drawing and a
//! reference of it, so that every block command works on it; in a sketch
//! it is a sketch block and an instance (the model's part).
//!
//! - **The stored form** ([`Symbol`]) is the same in every library: an id
//!   that stays when the symbol is replaced, a version that goes up then,
//!   its name, group and search words, its size and the block as a clip of
//!   the drafting clipboard ([`Clip`]: the block, those it holds and the
//!   layers, line types and styles they use). A symbol made in a sketch
//!   also keeps the sketch blocks it was made as ([`SketchForm`]), so that
//!   it goes back into a sketch with its constraints and dimensions.
//! - **Libraries** ([`SymbolLibrary`]): This Design, My Library and the
//!   read-only one that comes with MitCad ([`standard`]).
//! - **Sizes** ([`SymbolSize`]): a True Size symbol keeps the size it was
//!   drawn at and follows the scale of the view it is seen in or placed
//!   beside; a Paper Size one measures the same on paper at every scale,
//!   its references annotative with a representation at each model space
//!   viewport's scale ([`Drafting::add_symbol_scales`]).
//! - **Marks**: a block placed from a library says which symbol and
//!   version it is ([`SymbolMark`], extended data [`SYMBOL_APP`]).
//!   Replacing the library's symbol changes no drawing;
//!   [`Drafting::update_symbol`] puts the library's present form into a
//!   drawing's block on request.
//!
//! Nothing here reads a file: the caller gives the libraries.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use mitcad_geom2d::geometry::{P2, dist, sub};

use crate::annotation::{
    ANNOTATIVE_APP, AnnoScale, Annotate, Annotative, ScaleEntry, ScaleRep, set_annotative_flag,
    shown,
};
use crate::blocks::import::free_paper;
use crate::blocks::{InsertSpec, attribute_defs};
use crate::clipboard::{self, Clip, Needs};
use crate::entity::{Entity, EntityKind, Polyline, Vertex};
use crate::handle::Handle;
use crate::raw::{Attached, RawGroup, XData};
use crate::rect::Rect;
use crate::render::{PenGroup, ViewSpec, render_entities};
use crate::sketch_interop::{SketchRole, clip_drawing};
use crate::space::{Drafting, SpaceId};
use crate::store::{Store, StoreItem};
use crate::tables::BlockDef;
use crate::xref::is_xref;

pub mod search;
pub mod standard;

/// The application name of the extended data on a block placed from a
/// library ([`SymbolMark`]).
pub const SYMBOL_APP: &str = "MITCAD_SYMBOL";
/// The saved form's version: a reader refuses a newer one in words.
pub const SYMBOL_SCHEMA: u32 = 1;
/// The `format` of a library file and of a symbol's own file.
pub const LIBRARY_FORMAT: &str = "mitcad-symbols";
/// The most characters a symbol's name, a group or the search words have.
pub const MAX_NAME: usize = 200;

/// Where a symbol is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SymbolLibrary {
    /// In the design's file.
    Design,
    /// On this computer, for every design.
    My,
    /// With the program, read only.
    Mitcad,
}

impl SymbolLibrary {
    /// In the order a symbol named without its library is looked up in.
    pub const ALL: [SymbolLibrary; 3] = [
        SymbolLibrary::Design,
        SymbolLibrary::My,
        SymbolLibrary::Mitcad,
    ];

    /// What JSON and typed names call it.
    pub fn key(self) -> &'static str {
        match self {
            SymbolLibrary::Design => "design",
            SymbolLibrary::My => "my",
            SymbolLibrary::Mitcad => "mitcad",
        }
    }

    pub fn of_key(key: &str) -> Option<SymbolLibrary> {
        let key = key.trim();
        SymbolLibrary::ALL
            .into_iter()
            .find(|l| l.key().eq_ignore_ascii_case(key))
    }

    /// What the UI calls it.
    pub fn title(self) -> &'static str {
        match self {
            SymbolLibrary::Design => "This Design",
            SymbolLibrary::My => "My Library",
            SymbolLibrary::Mitcad => "MitCad",
        }
    }
}

/// How a symbol's size goes with the scale of a view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SymbolSize {
    /// The size it was drawn at.
    #[default]
    True,
    /// The same on paper at any scale.
    Paper,
}

/// A symbol made in a sketch, as sketch blocks: the model's
/// (`mitcad_sketch::block::SketchBlock`, the symbol's own first, then
/// those it holds), which this crate only carries.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SketchForm {
    pub blocks: serde_json::Value,
    /// What of the selection a sketch block cannot hold (texts).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub left_out: usize,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// A symbol of a library.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Symbol {
    /// Unique in its library; stays when the symbol is replaced.
    pub id: String,
    /// From 1, one more each time its drawing is replaced.
    pub version: u32,
    pub name: String,
    /// Its group, `/` between a group and its subgroup; empty for none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
    /// The further words it is found by.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub words: String,
    #[serde(default)]
    pub size: SymbolSize,
    /// One reference of the symbol's block with the blocks and table
    /// entries it needs. `mm_per_unit` is what a unit of the block
    /// measures: of a Paper Size symbol, on paper; None for a symbol of a
    /// unitless drawing.
    pub clip: Clip,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sketch: Option<SketchForm>,
}

/// What a symbol is called and how it is found: what Export as Symbol
/// asks beside the selection.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SymbolLabel {
    pub name: String,
    pub group: String,
    pub words: String,
    pub size: SymbolSize,
}

impl SymbolLabel {
    /// The label with the spaces around its parts and empty subgroups
    /// left out; refused in words for a name or a text that does not do.
    pub fn checked(&self) -> Result<SymbolLabel, String> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err("A symbol needs a name.".to_string());
        }
        for text in [name, &self.group, &self.words] {
            if text.chars().count() > MAX_NAME {
                return Err(
                    "A symbol's name, group and search words have at most 200 letters each."
                        .to_string(),
                );
            }
            if text.chars().any(char::is_control) {
                return Err(
                    "A symbol's name, group and search words are one line each.".to_string()
                );
            }
        }
        Ok(SymbolLabel {
            name: name.to_string(),
            group: tidy_group(&self.group),
            words: self.words.split_whitespace().collect::<Vec<_>>().join(" "),
            size: self.size,
        })
    }
}

/// A group as typed without the spaces around its parts and without empty
/// parts (`Electrical / Contacts/` is `Electrical/Contacts`).
pub fn tidy_group(group: &str) -> String {
    group
        .split('/')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("/")
}

/// The block name a symbol's name gives: the letters a block's name
/// cannot have (`5/2 Valve`) become `-`.
pub fn block_name(name: &str) -> String {
    let name: String = name
        .trim()
        .chars()
        .map(|c| {
            if "<>/\\\":;?*|,=`".contains(c) || c.is_control() {
                '-'
            } else {
                c
            }
        })
        .collect();
    if name.is_empty() {
        "Symbol".to_string()
    } else {
        name
    }
}

/// `name`, or `name (2)`, `name (3)`, … when `taken` (lower case) has it;
/// the name given is taken then.
fn free_name(name: &str, taken: &mut BTreeSet<String>) -> String {
    if taken.insert(name.to_lowercase()) {
        return name.to_string();
    }
    (2u32..)
        .map(|n| format!("{name} ({n})"))
        .find(|n| taken.insert(n.to_lowercase()))
        .expect("the numbers go on")
}

impl Symbol {
    /// The label it was given.
    pub fn label(&self) -> SymbolLabel {
        SymbolLabel {
            name: self.name.clone(),
            group: self.group.clone(),
            words: self.words.clone(),
            size: self.size,
        }
    }

    /// Reads a symbol from its JSON; refused in words when it is not one
    /// or its clip is of a newer MitCad.
    pub fn from_json(value: serde_json::Value) -> Result<Symbol, String> {
        let symbol: Symbol = serde_json::from_value(value)
            .map_err(|_| "The file holds a symbol MitCad cannot read.".to_string())?;
        if symbol.clip.version > clipboard::CLIP_VERSION {
            return Err(NEWER.to_string());
        }
        if symbol.root().is_none() {
            return Err("The file holds a symbol without its block.".to_string());
        }
        Ok(symbol)
    }

    /// The symbol's own block in its clip.
    pub fn root(&self) -> Option<&clipboard::ClipBlock> {
        let EntityKind::Insert(insert) = &self.clip.entities.first()?.kind else {
            return None;
        };
        self.clip
            .blocks
            .iter()
            .find(|b| b.block.handle == insert.block)
    }

    /// Its attributes a placed one asks values of: tag, prompt, default.
    pub fn attributes(&self) -> Vec<(String, String, String)> {
        let Some(root) = self.root() else {
            return Vec::new();
        };
        root.entities
            .iter()
            .filter_map(|e| match &e.kind {
                EntityKind::AttDef(a) if a.modes & crate::blocks::ATTRIBUTE_CONSTANT == 0 => {
                    Some((a.tag.clone(), a.prompt.clone(), a.text.text.clone()))
                }
                _ => None,
            })
            .collect()
    }

    /// What a sketch can hold of it: its lines, arcs, curves and points in
    /// millimeters with the base point at the origin (a filled triangle's
    /// outline), what each is, and how many of its texts, hatches,
    /// attributes and the like are left out.
    pub fn sketch_drawing(&self) -> (mitcad_dxf::Drawing, Vec<SketchRole>, usize) {
        let mut clip = self.clip.clone();
        for block in &mut clip.blocks {
            for e in &mut block.entities {
                if let EntityKind::Solid(s) | EntityKind::Trace(s) = &e.kind {
                    let [a, b, c, d] = s.corners;
                    let mut ring = vec![Vertex::at(a), Vertex::at(b)];
                    if d != c {
                        ring.push(Vertex::at(d));
                    }
                    ring.push(Vertex::at(c));
                    e.kind = EntityKind::Polyline(Polyline::new(ring, true));
                }
            }
        }
        let flat = clip_drawing(&clip);
        let mut drawing = flat.drawing.clone();
        drawing.entities.clear();
        let mut roles = Vec::new();
        let mut left_out = flat.left_out;
        for (i, entity) in flat.drawing.entities.into_iter().enumerate() {
            if matches!(entity.geometry, mitcad_dxf::Geometry::Text(_)) {
                left_out += 1;
                continue;
            }
            drawing.entities.push(entity);
            roles.push(flat.roles.get(i).copied().unwrap_or_default());
        }
        (drawing, roles, left_out)
    }

    /// Whether two symbols draw the same: all but their id, version and
    /// label.
    pub fn same_drawing(&self, other: &Symbol) -> bool {
        self.size == other.size && self.clip == other.clip && self.sketch == other.sketch
    }
}

/// What a reader says of a library file of a newer MitCad.
pub const NEWER: &str = "The symbols come from a newer MitCad: update to use them.";

// --- Library files ------------------------------------------------------------------

/// A library as one file (Export and Import), and My Library's file of
/// one symbol.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LibraryFile {
    /// [`LIBRARY_FORMAT`].
    pub format: String,
    /// The version it is written in ([`SYMBOL_SCHEMA`]).
    pub schema: u32,
    /// The library's name as it was exported; not used by a reader.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub symbols: Vec<Symbol>,
}

/// The text of a library file of these symbols.
pub fn library_text(name: &str, symbols: &[Symbol]) -> Result<String, String> {
    serde_json::to_string(&LibraryFile {
        format: LIBRARY_FORMAT.to_string(),
        schema: SYMBOL_SCHEMA,
        name: name.to_string(),
        symbols: symbols.to_vec(),
    })
    .map_err(|_| "The symbols could not be written.".to_string())
}

/// Reads a library file's symbols, whole or not at all.
pub fn read_library(text: &str) -> Result<Vec<Symbol>, String> {
    #[derive(Deserialize)]
    struct Raw {
        format: String,
        schema: u32,
        #[serde(default)]
        symbols: Vec<serde_json::Value>,
    }
    let raw: Raw = serde_json::from_str(text)
        .map_err(|_| "The file is no MitCad symbol library.".to_string())?;
    if raw.format != LIBRARY_FORMAT {
        return Err("The file is no MitCad symbol library.".to_string());
    }
    if raw.schema > SYMBOL_SCHEMA {
        return Err(NEWER.to_string());
    }
    raw.symbols.into_iter().map(Symbol::from_json).collect()
}

// --- Where a symbol came from --------------------------------------------------------

/// What a block placed from a library says of its symbol.
#[derive(Clone, Debug, PartialEq)]
pub struct SymbolMark {
    pub library: SymbolLibrary,
    pub id: String,
    pub version: u32,
    pub size: SymbolSize,
    /// What a unit of the block measures ([`Symbol::clip`]'s), so that an
    /// update to a form drawn in another unit keeps the references' size.
    pub mm_per_unit: Option<f64>,
}

impl SymbolMark {
    pub fn of_symbol(library: SymbolLibrary, symbol: &Symbol) -> SymbolMark {
        SymbolMark {
            library,
            id: symbol.id.clone(),
            version: symbol.version,
            size: symbol.size,
            mm_per_unit: symbol.clip.mm_per_unit,
        }
    }

    fn xdata(&self) -> XData {
        let mut groups = vec![
            RawGroup::new(1000, format!("library={}", self.library.key())),
            RawGroup::new(1000, format!("id={}", self.id)),
            RawGroup::new(1000, format!("version={}", self.version)),
            RawGroup::new(
                1000,
                match self.size {
                    SymbolSize::True => "size=true",
                    SymbolSize::Paper => "size=paper",
                },
            ),
        ];
        if let Some(mm) = self.mm_per_unit {
            groups.push(RawGroup::new(1000, format!("mm={mm}")));
        }
        XData {
            app: SYMBOL_APP.to_string(),
            groups,
        }
    }

    /// The mark a block carries; None for a block of the drawing's own.
    pub fn of(attached: &Attached) -> Option<SymbolMark> {
        let x = attached.xdata_of(SYMBOL_APP)?;
        let value = |key: &str| {
            x.groups.iter().filter(|g| g.code() == 1000).find_map(|g| {
                let (k, v) = g.value().split_once('=')?;
                (k == key).then_some(v)
            })
        };
        Some(SymbolMark {
            library: SymbolLibrary::of_key(value("library")?)?,
            id: value("id")?.to_string(),
            version: value("version")?.parse().ok()?,
            size: match value("size") {
                Some("paper") => SymbolSize::Paper,
                _ => SymbolSize::True,
            },
            mm_per_unit: value("mm").and_then(|v| v.parse().ok()),
        })
    }
}

/// Puts a symbol's mark on a block, and marks it annotative or not by its
/// size.
fn set_mark(attached: &mut Attached, mark: &SymbolMark) {
    attached
        .xdata
        .retain(|x| !x.app.eq_ignore_ascii_case(SYMBOL_APP));
    attached.xdata.push(mark.xdata());
    if mark.size == SymbolSize::Paper {
        set_annotative_flag(attached, true);
    } else {
        attached
            .xdata
            .retain(|x| !x.app.eq_ignore_ascii_case(ANNOTATIVE_APP));
    }
}

/// What a copied block keeps of its attached data: a placed symbol's mark
/// and its annotative flag, so that a copy in another drawing is still
/// that symbol; nothing of any other block's.
pub(crate) fn kept_marks(attached: &Attached) -> Attached {
    if SymbolMark::of(attached).is_none() {
        return Attached::default();
    }
    Attached {
        xdata: attached
            .xdata
            .iter()
            .filter(|x| {
                x.app.eq_ignore_ascii_case(SYMBOL_APP) || x.app.eq_ignore_ascii_case(ANNOTATIVE_APP)
            })
            .cloned()
            .collect(),
        ..Attached::default()
    }
}

// --- What the libraries and the sheets give a command ---------------------------------

/// A view on a sheet: where it is and its scale (paper per model).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SymbolView {
    /// In the paper space's millimeters.
    pub rect: Rect,
    pub scale: f64,
}

/// What a symbol's size needs of the drawing outside its drafting data.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SymbolPlaces {
    /// Each sheet's views, by the key of its paper space.
    pub views: BTreeMap<String, Vec<SymbolView>>,
    /// The annotation factors (model per paper) of the views of the model
    /// space.
    pub factors: Vec<f64>,
}

impl SymbolPlaces {
    /// The scale a True Size symbol is drawn at in a space: 1 in the model
    /// space; on a sheet the scale of the view the point is in (the
    /// smallest of several), else of the nearest one; 1 on a sheet without
    /// views.
    pub fn scale_at(&self, space: &SpaceId, at: P2) -> f64 {
        let SpaceId::Paper(key) = space else {
            return 1.0;
        };
        let Some(views) = self.views.get(key) else {
            return 1.0;
        };
        let good = |v: &&SymbolView| v.scale.is_finite() && v.scale > 0.0;
        let inside = views
            .iter()
            .filter(good)
            .filter(|v| v.rect.contains(at))
            .min_by(|a, b| area(&a.rect).total_cmp(&area(&b.rect)));
        inside
            .or_else(|| {
                views.iter().filter(good).min_by(|a, b| {
                    rect_distance(&a.rect, at).total_cmp(&rect_distance(&b.rect, at))
                })
            })
            .map_or(1.0, |v| v.scale)
    }
}

fn area(r: &Rect) -> f64 {
    r.width() * r.height()
}

fn rect_distance(r: &Rect, p: P2) -> f64 {
    dist(
        p,
        [
            p[0].clamp(r.min[0], r.max[0]),
            p[1].clamp(r.min[1], r.max[1]),
        ],
    )
}

/// How the Add Symbol command finds a symbol by a text: `library:name`,
/// `library:id`, or a name or id alone.
type Read = dyn Fn(&str) -> Result<(SymbolLibrary, Arc<Symbol>), String> + Send + Sync;

/// The libraries and the sheets' views as the caller gives them to the
/// command line.
#[derive(Clone)]
pub struct SymbolSource {
    read: Arc<Read>,
    pub places: SymbolPlaces,
}

impl std::fmt::Debug for SymbolSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SymbolSource")
            .field("places", &self.places)
            .finish_non_exhaustive()
    }
}

impl SymbolSource {
    pub fn new(
        read: impl Fn(&str) -> Result<(SymbolLibrary, Arc<Symbol>), String> + Send + Sync + 'static,
        places: SymbolPlaces,
    ) -> SymbolSource {
        SymbolSource {
            read: Arc::new(read),
            places,
        }
    }

    pub fn read(&self, text: &str) -> Result<(SymbolLibrary, Arc<Symbol>), String> {
        (self.read)(text)
    }
}

/// The symbol a text names among the libraries' ([`SymbolSource`]): its
/// library's key first (`my:Lamp`), else looked up in This Design, My
/// Library and MitCad, by id, then by name in any case.
pub fn named<'a>(
    libraries: &'a [(SymbolLibrary, Vec<Arc<Symbol>>)],
    text: &str,
) -> Option<(SymbolLibrary, &'a Arc<Symbol>)> {
    let text = text.trim();
    let (only, wanted) = match text.split_once(':') {
        Some((key, rest)) if SymbolLibrary::of_key(key).is_some() => {
            (SymbolLibrary::of_key(key), rest.trim())
        }
        _ => (None, text),
    };
    if wanted.is_empty() {
        return None;
    }
    let lower = wanted.to_lowercase();
    SymbolLibrary::ALL
        .into_iter()
        .filter(|l| only.is_none_or(|o| o == *l))
        .find_map(|l| {
            let (_, symbols) = libraries.iter().find(|(k, _)| *k == l)?;
            symbols
                .iter()
                .find(|s| s.id == wanted)
                .or_else(|| symbols.iter().find(|s| s.name.to_lowercase() == lower))
                .map(|s| (l, s))
        })
}

// --- Making a symbol ------------------------------------------------------------------

/// The middle of the entities' extents: the base point offered until one
/// is clicked. A block reference alone: its insertion point, its block's
/// own base.
pub fn default_base(d: &Drafting, space: &SpaceId, handles: &[Handle]) -> Option<P2> {
    let store = d.space(space)?;
    if let [only] = handles
        && let Some(e) = store.get(*only)
        && let EntityKind::Insert(i) = &e.kind
    {
        return Some(i.at);
    }
    handles
        .iter()
        .filter_map(|h| store.get(*h))
        .filter_map(|e| e.extent().rect())
        .reduce(|a, b| a.union(&b))
        .map(|r| r.center())
}

/// Whether an entity can be part of a symbol: not a viewport, an underlay,
/// an external reference or an entity MitCad does not read.
fn exportable(d: &Drafting, e: &Entity) -> bool {
    match &e.kind {
        EntityKind::Viewport(_) | EntityKind::PdfUnderlay(_) | EntityKind::Unknown(_) => false,
        EntityKind::Region(r) => !r.loops.is_empty(),
        EntityKind::Insert(i) => d.tables.blocks.get(i.block).is_some_and(|b| !is_xref(b)),
        _ => true,
    }
}

/// A symbol made of entities of a drawing's space, which stay as they
/// are, with its base point at `base` ([`default_base`] when None). One
/// block reference alone gives its block. Annotative entities go in as
/// the current annotation scale shows them. The id and the version are
/// the caller's to give (empty and 1 here).
pub fn from_drafting(
    d: &Drafting,
    space: &SpaceId,
    handles: &[Handle],
    base: Option<P2>,
    label: &SymbolLabel,
) -> Result<Symbol, String> {
    let label = label.checked()?;
    let store = d
        .space(space)
        .ok_or_else(|| "The drawing has no such space.".to_string())?;
    if handles.is_empty() {
        return Err("Select the lines and texts of the symbol first.".to_string());
    }
    let mut kept: Vec<Handle> = Vec::with_capacity(handles.len());
    for h in handles.iter().collect::<BTreeSet<_>>() {
        let e = store
            .get(*h)
            .ok_or_else(|| "Something selected is not there any more.".to_string())?;
        if exportable(d, e) {
            kept.push(*h);
        }
    }
    let left_out = handles.iter().collect::<BTreeSet<_>>().len() - kept.len();
    if kept.is_empty() {
        return Err(
            "The selection cannot be a symbol: views, underlays and external references stay \
             in their drawing."
                .to_string(),
        );
    }
    let base = match base {
        Some(b) if b.iter().all(|v| v.is_finite()) => b,
        Some(_) => return Err("The base point is not a point.".to_string()),
        None => default_base(d, space, &kept).unwrap_or([0.0, 0.0]),
    };
    let factor = match space {
        SpaceId::Model => d.annotation_factor(),
        SpaceId::Paper(_) => 1.0,
    };
    let unit = match space {
        SpaceId::Model => d.units().mm_per_unit(),
        SpaceId::Paper(_) => Some(1.0),
    };
    let mut work = d.clone();
    // Blocks' own block edit, constraints and the like stay behind: only
    // the reference below is copied.
    let (block, drawn) = match single_reference(d, store, &kept) {
        Some((block, entity)) => {
            let EntityKind::Insert(i) = &entity.kind else {
                return Err("The selection cannot be a symbol.".to_string());
            };
            // The base point in the block's own coordinates.
            let by = sub(base, i.at);
            let (s, c) = i.rotation.sin_cos();
            let local = [
                (by[0] * c + by[1] * s) / i.scale[0],
                (by[1] * c - by[0] * s) / i.scale[1],
            ];
            if let Some(def) = work.tables_mut().blocks.get_mut(block) {
                def.base = [def.base[0] + local[0], def.base[1] + local[1]];
            }
            // On paper the reference measures its block times its scale;
            // an annotative one is drawn for its default scale.
            let at = entity
                .common
                .annotative
                .as_deref()
                .and_then(|a| a.scales.first())
                .map_or(factor, |r| r.scale.factor());
            let drawn = match label.size {
                SymbolSize::True => 1.0,
                SymbolSize::Paper => i.scale[0].abs() / at,
            };
            (block, drawn)
        }
        None => {
            // The entities as the space shows them now, without scales of
            // their own: the symbol as a whole has them.
            if let Some(space) = work.space_mut(space) {
                space.modify_many(&kept, |e| {
                    if e.common.annotative.is_some() {
                        let mut now = shown(e, factor).into_owned();
                        now.common.annotative = None;
                        *e = now;
                    }
                });
            }
            let mut taken: BTreeSet<String> = work
                .tables
                .blocks
                .iter()
                .map(|b| b.name.to_lowercase())
                .collect();
            let name = free_name(&block_name(&label.name), &mut taken);
            let (block, _) =
                work.define_block(space, &name, base, &kept, crate::blocks::Originals::Keep)?;
            let drawn = match label.size {
                SymbolSize::True => 1.0,
                SymbolSize::Paper => 1.0 / factor,
            };
            (block, drawn)
        }
    };
    let clip = block_clip(&mut work, block, &label)?;
    let mut clip = clip;
    clip.mm_per_unit = unit.map(|mm| mm * drawn);
    clip.left_out = left_out;
    Ok(Symbol {
        id: String::new(),
        version: 1,
        name: label.name,
        group: label.group,
        words: label.words,
        size: label.size,
        clip,
        sketch: None,
    })
}

/// The block and the reference when the selection is one plain block
/// reference (not an array).
fn single_reference<'a>(
    d: &Drafting,
    store: &'a Store<Entity>,
    handles: &[Handle],
) -> Option<(Handle, &'a Entity)> {
    let [only] = handles else { return None };
    let entity = store.get(*only)?.as_ref();
    let EntityKind::Insert(i) = &entity.kind else {
        return None;
    };
    let plain = i.columns <= 1
        && i.rows <= 1
        && entity.common.xclip.is_none()
        && i.scale.iter().all(|s| s.is_finite() && *s != 0.0);
    (plain && d.tables.blocks.contains(i.block)).then_some((i.block, entity))
}

/// The clip of one reference of a block of `work`, the block named and
/// described for the symbol, free of what another library said of it.
fn block_clip(work: &mut Drafting, block: Handle, label: &SymbolLabel) -> Result<Clip, String> {
    let key = free_paper(work, "SYMBOL");
    work.papers.insert(key.clone(), Store::new());
    let space = SpaceId::Paper(key);
    let common = work.new_common();
    let reference = work.insert_block(&space, common, &InsertSpec::at(block, [0.0, 0.0]))?;
    let mut clip = clipboard::copy(work, &space, &[reference], [0.0, 0.0])?;
    if clip.blocks.iter().any(|b| is_xref(&b.block)) {
        return Err(
            "The selection holds an external reference, which stays in its drawing.".to_string(),
        );
    }
    let name = block_name(&label.name);
    for b in &mut clip.blocks {
        b.block.attached = Attached::default();
        // Its entities are the clip block's: held here too, a symbol would
        // not equal the same one read from its file (`same_drawing`).
        b.block.entities = Store::new();
        if b.block.handle == block {
            b.block.name = name.clone();
            b.block.anonymous = false;
        }
    }
    Ok(clip)
}

// --- Placing a symbol -----------------------------------------------------------------

/// A symbol placed in a drawing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    /// The block reference.
    pub handle: Handle,
    /// The drawing's block of the symbol.
    pub block: Handle,
    /// The scale of the view beside it that a True Size symbol on a sheet
    /// was drawn at; 1 elsewhere.
    pub view_scale: f64,
}

/// Where and how a symbol is placed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlaceSpec {
    /// Where its base point goes, in the space's coordinates.
    pub at: P2,
    /// Radians, counter-clockwise.
    pub rotation: f64,
    /// Attribute values by tag; those left out take their defaults.
    pub values: BTreeMap<String, String>,
}

impl Drafting {
    /// The drawing's block of this version of a symbol; None when the
    /// drawing has none (or only of another version, which stays as it
    /// is).
    pub fn symbol_block(&self, library: SymbolLibrary, symbol: &Symbol) -> Option<Handle> {
        self.tables
            .blocks
            .iter()
            .find(|b| {
                SymbolMark::of(&b.attached).is_some_and(|m| {
                    m.library == library && m.id == symbol.id && m.version == symbol.version
                })
            })
            .map(|b| b.handle)
    }

    /// Copies a symbol's block into the drawing with what it needs: the
    /// layers, line types and styles merged by name, as Insert merges a
    /// file's; the blocks under names free in the drawing.
    fn import_symbol(&mut self, library: SymbolLibrary, symbol: &Symbol) -> Result<Handle, String> {
        let root = symbol
            .root()
            .ok_or_else(|| "The symbol has no block.".to_string())?
            .block
            .handle;
        let mut clip = symbol.clip.clone();
        let mut taken: BTreeSet<String> = self
            .tables
            .blocks
            .iter()
            .map(|b| b.name.to_lowercase())
            .collect();
        let mut root_name = String::new();
        // The symbol's own block first, so that it has the name.
        for b in clip.blocks.iter_mut().filter(|b| b.block.handle == root) {
            root_name = free_name(&block_name(&symbol.name), &mut taken);
            b.block.name = root_name.clone();
            b.block.anonymous = false;
            set_mark(
                &mut b.block.attached,
                &SymbolMark::of_symbol(library, symbol),
            );
        }
        for b in clip
            .blocks
            .iter_mut()
            .filter(|b| b.block.handle != root && !b.block.anonymous)
        {
            b.block.name = free_name(&b.block.name, &mut taken);
        }
        // Into a space of the copy's own, then dropped with the reference:
        // the definitions stay.
        let key = free_paper(self, "SYMBOL");
        self.papers.insert(key.clone(), Store::new());
        clip.mm_per_unit = None;
        let pasted = clipboard::paste(self, &SpaceId::Paper(key.clone()), &clip, [0.0, 0.0]);
        self.papers.remove(&key);
        pasted?;
        self.tables
            .blocks
            .by_name(&root_name)
            .map(|b| b.handle)
            .ok_or_else(|| "The symbol could not be copied into the drawing.".to_string())
    }

    /// Places a symbol of a library with its base point at `spec.at`: a
    /// reference of the drawing's block of it, which is made when the
    /// drawing has none of this version.
    pub fn place_symbol(
        &mut self,
        space: &SpaceId,
        library: SymbolLibrary,
        symbol: &Symbol,
        spec: &PlaceSpec,
        places: &SymbolPlaces,
    ) -> Result<Placed, String> {
        if self.space(space).is_none() {
            return Err("The drawing has no such space.".to_string());
        }
        let block = match self.symbol_block(library, symbol) {
            Some(block) => block,
            None => self.import_symbol(library, symbol)?,
        };
        let to = match space {
            SpaceId::Model => self.units().mm_per_unit(),
            SpaceId::Paper(_) => Some(1.0),
        };
        let unit = match (symbol.clip.mm_per_unit, to) {
            (Some(from), Some(to)) if from > 0.0 && to > 0.0 => from / to,
            _ => 1.0,
        };
        let mut view_scale = 1.0;
        let scale = match symbol.size {
            SymbolSize::True => {
                view_scale = places.scale_at(space, spec.at);
                unit * view_scale
            }
            SymbolSize::Paper => match space {
                SpaceId::Model => unit * self.annotation_factor(),
                SpaceId::Paper(_) => unit,
            },
        };
        let mut insert = InsertSpec::at(block, spec.at);
        insert.scale = [scale, scale];
        insert.rotation = spec.rotation;
        insert.values = spec.values.clone();
        let common = self.new_common();
        let handle = self.insert_block(space, common, &insert)?;
        if symbol.size == SymbolSize::Paper {
            self.make_paper_size(space, handle, &places.factors);
        }
        Ok(Placed {
            handle,
            block,
            view_scale,
        })
    }

    /// Makes a reference drawn for the current scale annotative: at that
    /// scale and, in the model space, at each of the `factors`.
    fn make_paper_size(&mut self, space: &SpaceId, handle: Handle, factors: &[f64]) {
        let current = match space {
            SpaceId::Model => self.current_scale(),
            SpaceId::Paper(_) => self.scale_of_factor(1.0),
        };
        let mut annotative = Annotative::at(current);
        if *space == SpaceId::Model {
            for f in factors {
                if f.is_finite() && *f > 0.0 && annotative.position_of(*f).is_none() {
                    let scale = self.scale_of_factor(*f);
                    annotative.scales.push(ScaleRep::new(scale));
                }
            }
        }
        if let Some(store) = self.space_mut(space) {
            store.modify(handle, |e| e.common.annotative = Some(Box::new(annotative)));
        }
    }

    /// The scale list's scale of a factor, added to the list when it has
    /// none.
    fn scale_of_factor(&mut self, factor: f64) -> AnnoScale {
        if let Some(e) = self.scale_list().iter().find(|e| e.scale.is_factor(factor)) {
            return e.scale.clone();
        }
        let scale = if factor >= 1.0 {
            AnnoScale::new(format!("1:{}", short(factor)), 1.0, factor)
        } else {
            AnnoScale::new(format!("{}:1", short(1.0 / factor)), 1.0 / factor, 1.0)
        };
        if self.add_list_scale(scale.clone()).is_err() {
            // A list with that name for another factor: this one beside it.
            let list = self.scale_list().into_owned();
            let name = (2u32..)
                .map(|n| format!("{} ({n})", scale.name))
                .find(|n| list.iter().all(|e| e.scale.name != *n))
                .expect("the numbers go on");
            let scale = AnnoScale::new(name, scale.paper, scale.drawing);
            self.tables_mut()
                .scales
                .push(ScaleEntry::new(scale.clone()));
            return scale;
        }
        scale
    }

    /// The Paper Size symbols of the model space without a representation
    /// at some of the `factors`, with those they lack.
    fn missing_symbol_scales(&self, factors: &[f64]) -> Vec<(Handle, Vec<f64>)> {
        let blocks: BTreeSet<Handle> = self
            .tables
            .blocks
            .iter()
            .filter(|b| SymbolMark::of(&b.attached).is_some_and(|m| m.size == SymbolSize::Paper))
            .map(|b| b.handle)
            .collect();
        if blocks.is_empty() || factors.is_empty() {
            return Vec::new();
        }
        self.model
            .iter()
            .filter_map(|e| {
                let EntityKind::Insert(i) = &e.kind else {
                    return None;
                };
                let a = e.common.annotative.as_deref()?;
                if !blocks.contains(&i.block) || a.scales.is_empty() {
                    return None;
                }
                let mut lacks: Vec<f64> = Vec::new();
                for f in factors {
                    let known = |g: &f64| crate::annotation::same_factor(*g, *f);
                    if f.is_finite()
                        && *f > 0.0
                        && a.position_of(*f).is_none()
                        && !lacks.iter().any(known)
                    {
                        lacks.push(*f);
                    }
                }
                (!lacks.is_empty()).then_some((e.handle, lacks))
            })
            .collect()
    }

    /// Whether [`Drafting::add_symbol_scales`] has something to add.
    pub fn lacks_symbol_scales(&self, factors: &[f64]) -> bool {
        !self.missing_symbol_scales(factors).is_empty()
    }

    /// Gives every Paper Size symbol of the model space a representation at
    /// each of the `factors` (a view of the model space made or its scale
    /// changed), so that it measures the same on paper there too. Whether
    /// any had none yet.
    pub fn add_symbol_scales(&mut self, factors: &[f64]) -> bool {
        let missing = self.missing_symbol_scales(factors);
        for (handle, lacks) in &missing {
            let scales: Vec<AnnoScale> = lacks.iter().map(|f| self.scale_of_factor(*f)).collect();
            self.model.modify(*handle, |e| {
                if let Some(a) = e.common.annotative.as_deref_mut() {
                    a.scales.extend(scales.into_iter().map(ScaleRep::new));
                }
            });
        }
        !missing.is_empty()
    }

    // --- Update from Library ------------------------------------------------------

    /// Puts a library's present form of a symbol into the drawing's
    /// `block` of it: every reference, in every space and in other blocks,
    /// shows the new form where it is, with its turn, its values and its
    /// size on paper or in the drawing. False when the block is of that
    /// version already.
    pub fn update_symbol(
        &mut self,
        block: Handle,
        library: SymbolLibrary,
        symbol: &Symbol,
        places: &SymbolPlaces,
    ) -> Result<bool, String> {
        let old = self
            .tables
            .blocks
            .get(block)
            .ok_or_else(|| "The drawing has no such block.".to_string())?;
        let mark = SymbolMark::of(&old.attached)
            .ok_or_else(|| "The block was not placed from a symbol library.".to_string())?;
        if mark.library == library && mark.id == symbol.id && mark.version == symbol.version {
            return Ok(false);
        }
        if self.block_edit().is_some() {
            return Err("Close the block being edited first.".to_string());
        }
        // The blocks only the old form held go with it.
        let held = held_deep(self, block);
        if let Some(def) = self.tables_mut().blocks.get_mut(block) {
            def.entities = Store::new();
        }
        self.drop_unused(&held);
        let new = self.import_symbol(library, symbol)?;
        let made = self
            .tables_mut()
            .blocks
            .remove(new)
            .ok_or_else(|| "The symbol could not be copied into the drawing.".to_string())?;
        if let Some(def) = self.tables_mut().blocks.get_mut(block) {
            *def = BlockDef {
                handle: block,
                name: def.name.clone(),
                begin: def.begin,
                end: def.end,
                record: std::mem::take(&mut def.record),
                ..made
            };
        }
        // The references keep the size they show it at.
        let ratio = match (mark.mm_per_unit, symbol.clip.mm_per_unit) {
            (Some(old), Some(new)) if old > 0.0 && new > 0.0 => new / old,
            _ => 1.0,
        };
        let spaces: Vec<SpaceId> = std::iter::once(SpaceId::Model)
            .chain(self.papers.keys().cloned().map(SpaceId::Paper))
            .collect();
        for space in spaces {
            self.resize_references(&space, block, ratio, mark.size, symbol.size, places);
        }
        if ratio != 1.0 {
            let holders: Vec<Handle> = self.tables.blocks.handles().collect();
            for h in holders {
                let inside = references_in(self.tables.blocks.get(h).map(|b| &b.entities), block);
                if !inside.is_empty()
                    && let Some(def) = self.tables_mut().blocks.get_mut(h)
                {
                    def.entities.modify_many(&inside, |e| e.kind.rescale(ratio));
                }
            }
        }
        self.block_changed(block);
        Ok(true)
    }

    /// The references of an updated block in a space, scaled for its new
    /// unit and made to follow or not to follow the scale as its size now
    /// says.
    fn resize_references(
        &mut self,
        space: &SpaceId,
        block: Handle,
        ratio: f64,
        old: SymbolSize,
        new: SymbolSize,
        places: &SymbolPlaces,
    ) {
        let handles = references_in(self.space(space), block);
        if handles.is_empty() {
            return;
        }
        let factor = self.annotation_factor();
        let model = *space == SpaceId::Model;
        if let Some(store) = self.space_mut(space) {
            store.modify_many(&handles, |e| {
                let EntityKind::Insert(i) = &e.kind else {
                    return;
                };
                let beside = places.scale_at(space, i.at);
                let own = e
                    .common
                    .annotative
                    .as_deref()
                    .and_then(|a| a.scales.first())
                    .map_or(factor, |r| r.scale.factor());
                let by = match (old, new) {
                    (SymbolSize::True, SymbolSize::Paper) if model => factor,
                    (SymbolSize::True, SymbolSize::Paper) => 1.0 / beside,
                    (SymbolSize::Paper, SymbolSize::True) if model => 1.0 / own,
                    (SymbolSize::Paper, SymbolSize::True) => beside,
                    _ => 1.0,
                };
                e.kind.rescale(ratio * by);
                if new == SymbolSize::True {
                    e.common.annotative = None;
                }
            });
        }
        if old == SymbolSize::True && new == SymbolSize::Paper {
            for h in handles {
                self.make_paper_size(space, h, &places.factors);
            }
        }
    }

    /// Removes the blocks of `candidates` nothing in the drawing uses any
    /// more.
    fn drop_unused(&mut self, candidates: &BTreeSet<Handle>) {
        if candidates.is_empty() {
            return;
        }
        let mut needs = Needs::default();
        for store in std::iter::once(&self.model).chain(self.papers.values()) {
            for e in store.iter() {
                needs.entity(e);
            }
        }
        for b in self
            .tables
            .blocks
            .iter()
            .filter(|b| !candidates.contains(&b.handle))
        {
            for e in b.entities.iter() {
                needs.entity(e);
            }
        }
        needs
            .dim_styles
            .extend(self.tables.dim_styles.handles().collect::<Vec<_>>());
        needs
            .mleader_styles
            .extend(self.tables.mleader_styles.handles().collect::<Vec<_>>());
        needs.close(&self.tables);
        let unused: Vec<Handle> = candidates
            .iter()
            .copied()
            .filter(|h| !needs.blocks.contains(h))
            .collect();
        let tables = self.tables_mut();
        for h in unused {
            tables.blocks.remove(h);
        }
    }
}

/// A factor as a scale's name writes it: up to four decimals, no zeros at
/// the end.
fn short(v: f64) -> String {
    let text = format!("{v:.4}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The references of a block in a store.
fn references_in(store: Option<&Store<Entity>>, block: Handle) -> Vec<Handle> {
    store
        .map(|s| {
            s.iter()
                .filter(|e| matches!(&e.kind, EntityKind::Insert(i) if i.block == block))
                .map(|e| e.handle)
                .collect()
        })
        .unwrap_or_default()
}

/// The blocks a block holds, directly or through others, without it.
fn held_deep(d: &Drafting, block: Handle) -> BTreeSet<Handle> {
    let mut out: BTreeSet<Handle> = BTreeSet::new();
    let mut todo = vec![block];
    while let Some(b) = todo.pop() {
        let Some(def) = d.tables.blocks.get(b) else {
            continue;
        };
        for h in crate::blocks::held_blocks(def) {
            if h != block && out.insert(h) {
                todo.push(h);
            }
        }
    }
    out
}

// --- Pictures --------------------------------------------------------------------------

/// A symbol as a list or a card paints it, with its attributes' defaults.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Picture {
    /// What it takes, in the units of its block, its base point at the
    /// origin; a view leaves its own margin.
    pub rect: Rect,
    /// Its lines, fills, dots and texts in one pen group.
    pub draw: PenGroup,
}

/// Draws a symbol for a picture, finer than a picture `pixels` across
/// shows.
pub fn picture(symbol: &Symbol, pixels: f64) -> Result<Picture, String> {
    let mut d = Drafting::new();
    let mut plain = symbol.clone();
    // At its own size, whatever its unit and its kind of size.
    plain.clip.mm_per_unit = None;
    plain.size = SymbolSize::True;
    let placed = d.place_symbol(
        &SpaceId::Model,
        SymbolLibrary::Design,
        &plain,
        &PlaceSpec::default(),
        &SymbolPlaces::default(),
    )?;
    let rect = d
        .model
        .get(placed.handle)
        .and_then(|e| e.extent().rect())
        .unwrap_or_else(|| Rect::around([0.0, 0.0], 1.0));
    let size = rect.size().max(1e-6);
    let spec = ViewSpec {
        window: rect.inflate(size * 0.05),
        pixel: size / pixels.clamp(16.0, 4000.0),
        viewport_scale: None,
        frozen_layers: Vec::new(),
        view_height: None,
    };
    let draw = render_entities(&d, &SpaceId::Model, &spec, &[placed.handle])
        .map(|h| h.group)
        .unwrap_or_default();
    Ok(Picture { rect, draw })
}

/// The attribute definitions of a drawing's block, for a caller that asks
/// their values.
pub fn asked_values(d: &Drafting, block: Handle) -> Vec<crate::kinds::AttDef> {
    d.tables
        .blocks
        .get(block)
        .map(|b| attribute_defs(b).into_iter().cloned().collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests;
