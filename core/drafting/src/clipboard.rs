// SPDX-License-Identifier: MIT
//! The drafting clipboard (mitcad#4750): entities copied with a base
//! point and the table entries they need (layers, line types, text,
//! dimension, multiline, multileader and table styles, blocks with the
//! blocks they hold, image definitions), pasted into the same or another
//! drawing, in the same or another design.
//!
//! Pasting gives every entity, attribute and new table entry a new
//! handle and points the pasted entities' references at them: an entry
//! the target already has by name is the target's (its definition wins),
//! a missing one is copied; an anonymous block (a dimension's, a
//! table's) is always copied, under a free name. References between the
//! pasted entities (a hatch's boundary objects, a leader's annotation)
//! follow them; a reference to an entity not copied is dropped (a hatch
//! then is no longer associative). What other applications attached
//! (extension dictionaries, reactors, extended data) is not copied.
//!
//! The entities are placed with the base point at the insertion point,
//! scaled by the ratio of the two spaces' units when both have one (a
//! millimeter drawing's 25.4 into an inch drawing's 1), not when either
//! is unitless. A region's body, a viewport and an entity MitCad does not
//! read are not copied (counted in [`Clip::left_out`]). The move and scale
//! are the modify commands' transform (mitcad#4741), so every kind is
//! placed as Move and Scale place it.
//!
//! [`ClipSource`] says what the data is: a drawing's entities, or a
//! sketch's curves made into entities (mitcad#4754,
//! [`crate::sketch_interop::sketch_clip`]: millimeters, the layers `0` and
//! `construction`), which [`from_source`] takes and a paste places as any
//! clip.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use mitcad_geom2d::geometry::{P2, sub};

use crate::annotation::context_objects_of;
use crate::dimension::follow::{link_sources, relink};
use crate::dimension::style::{dimension_of, overrides as style_overrides, set_override};
use crate::entity::{Entity, EntityKind, LinetypeRef, PlotStyleRef};
use crate::handle::{Handle, HandleSeed};
use crate::kinds::MLeaderContent;
use crate::raw::{Attached, RawObject, XData};
use crate::rect::Rect;
use crate::sketch_interop::SKETCH_APP;
use crate::space::{Drafting, SpaceId};
use crate::store::{DrawPos, Store, StoreItem};
use crate::styles::{ImageDef, MLeaderStyle, MLineStyle, TableStyle};
use crate::tables::{
    BlockDef, DimStyle, DxfValue, Layer, Linetype, Table, TableEntry, Tables, TextStyle,
};
use crate::transform::Similarity;

/// The saved form's version: a reader refuses a newer one in words.
pub const CLIP_VERSION: u32 = 1;

/// What a clipboard's data came from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipSource {
    /// A drafting drawing's entities.
    #[default]
    Drafting,
    /// A sketch's curves as lines, circles, arcs, ellipses, splines and
    /// points (mitcad#4754, [`crate::sketch_interop`]).
    Sketch,
}

/// A block copied with its entities (a block's entities are not part of
/// its saved table entry).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClipBlock {
    pub block: BlockDef,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entities: Vec<Entity>,
}

/// Entities on the clipboard with what they need of their drawing's
/// tables.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub version: u32,
    #[serde(default)]
    pub source: ClipSource,
    /// Millimeters per unit of the space copied from; None for a unitless
    /// drawing's model space.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mm_per_unit: Option<f64>,
    /// The base point, in the copied space's coordinates.
    pub base: P2,
    /// The entities in draw order.
    pub entities: Vec<Entity>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<Layer>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub linetypes: Vec<Linetype>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub text_styles: Vec<TextStyle>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dim_styles: Vec<DimStyle>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<ClipBlock>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mline_styles: Vec<MLineStyle>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mleader_styles: Vec<MLeaderStyle>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub table_styles: Vec<TableStyle>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub image_defs: Vec<ImageDef>,
    /// How many selected entities were not copied (regions, viewports,
    /// entities MitCad does not read).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub left_out: usize,
    /// The context data objects of the annotative entities' representations
    /// (mitcad#5015): a paste gives the pasted entities copies of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub context_data: Vec<RawObject>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

impl Clip {
    /// Whether it holds no entity.
    pub fn is_empty(&self) -> bool {
        self.entities.is_empty()
    }

    /// Reads a clip from its JSON, refusing a newer version or another
    /// source in words.
    pub fn from_json(value: serde_json::Value) -> Result<Clip, String> {
        let clip: Clip = serde_json::from_value(value)
            .map_err(|e| format!("The clipboard holds no drafting entities: {e}."))?;
        if clip.version > CLIP_VERSION {
            return Err(
                "The clipboard's entities come from a newer MitCad: update to paste them."
                    .to_string(),
            );
        }
        from_source(clip)
    }
}

/// A clip as drafting entities, by its source: a drawing's entities as
/// they are; a sketch's curves (mitcad#4754) come as entities already
/// ([`crate::sketch_interop::sketch_clip`]), in millimeters, and are taken
/// as they are too.
pub fn from_source(clip: Clip) -> Result<Clip, String> {
    match clip.source {
        ClipSource::Drafting | ClipSource::Sketch => Ok(clip),
    }
}

/// Whether an entity is copied: a region whose body was not read, a
/// viewport, a PDF underlay (its page is the drawing's definition,
/// mitcad#5219) and an entity MitCad does not read are not.
fn copied(kind: &EntityKind) -> bool {
    match kind {
        EntityKind::Region(r) => !r.loops.is_empty(),
        EntityKind::Viewport(_) | EntityKind::PdfUnderlay(_) | EntityKind::Unknown(_) => false,
        _ => true,
    }
}

// --- Copy -------------------------------------------------------------------------

/// The table entries entities refer to, gathered as they are copied
/// (and as an external reference's are purged, mitcad#4755; and, by
/// Purge, as a drawing's entities use them: mitcad#4757).
#[derive(Default)]
pub(crate) struct Needs {
    pub(crate) layers: BTreeSet<Handle>,
    pub(crate) linetypes: BTreeSet<Handle>,
    pub(crate) text_styles: BTreeSet<Handle>,
    pub(crate) dim_styles: BTreeSet<Handle>,
    pub(crate) blocks: BTreeSet<Handle>,
    pub(crate) mline_styles: BTreeSet<Handle>,
    pub(crate) mleader_styles: BTreeSet<Handle>,
    pub(crate) table_styles: BTreeSet<Handle>,
    pub(crate) image_defs: BTreeSet<Handle>,
}

impl Needs {
    pub(crate) fn linetype(&mut self, r: LinetypeRef) {
        if let LinetypeRef::Handle(h) = r {
            self.linetypes.insert(h);
        }
    }

    pub(crate) fn entity(&mut self, e: &Entity) {
        self.layers.insert(e.common.layer);
        self.linetype(e.common.linetype);
        match &e.kind {
            EntityKind::Text(t) => {
                self.text_styles.insert(t.style);
            }
            EntityKind::AttDef(a) => {
                self.text_styles.insert(a.text.style);
            }
            EntityKind::MText(m) => {
                self.text_styles.insert(m.style);
            }
            EntityKind::Dimension(d) => {
                self.dim_styles.insert(d.style);
                self.blocks.extend(d.block);
            }
            EntityKind::ArcDimension(d) => {
                self.dim_styles.insert(d.dimension.style);
                self.blocks.extend(d.dimension.block);
            }
            EntityKind::Leader(l) => {
                self.dim_styles.insert(l.style);
            }
            EntityKind::Tolerance(t) => {
                self.dim_styles.insert(t.style);
            }
            EntityKind::Insert(i) => {
                self.blocks.insert(i.block);
                self.text_styles
                    .extend(i.attributes.iter().map(|a| a.style));
            }
            EntityKind::Image(i) => {
                self.image_defs.insert(i.definition);
            }
            EntityKind::MLine(m) => {
                self.mline_styles.insert(m.style);
            }
            EntityKind::MLeader(m) => {
                self.mleader_styles.insert(m.style);
                self.blocks.extend(m.arrow);
                match &m.content {
                    MLeaderContent::Text { style, .. } => {
                        self.text_styles.insert(*style);
                    }
                    MLeaderContent::Block { block, .. } => {
                        self.blocks.insert(*block);
                    }
                    MLeaderContent::Nothing => {}
                }
            }
            EntityKind::Table(t) => {
                self.table_styles.insert(t.style);
                self.blocks.extend(t.block);
                self.blocks.extend(t.cells.iter().filter_map(|c| c.block));
            }
            _ => {}
        }
    }

    /// Adds what the gathered entries need in turn (a layer's line type,
    /// a style's text style and blocks, a block's entities' entries), until
    /// nothing new is found.
    pub(crate) fn close(&mut self, tables: &Tables) {
        let mut seen_blocks: BTreeSet<Handle> = BTreeSet::new();
        loop {
            for h in self.dim_styles.clone() {
                if let Some(s) = tables.dim_styles.get(h) {
                    self.text_styles.insert(s.text_style);
                    self.blocks.extend(s.arrow_block);
                }
            }
            for h in self.mleader_styles.clone() {
                if let Some(s) = tables.mleader_styles.get(h) {
                    self.text_styles.extend(s.text_style);
                    self.blocks.extend(s.arrow);
                    self.blocks.extend(s.block);
                }
            }
            for h in self.table_styles.clone() {
                if let Some(s) = tables.table_styles.get(h) {
                    self.text_styles
                        .extend(s.cells.iter().map(|c| c.text_style));
                }
            }
            for h in self.mline_styles.clone() {
                if let Some(s) = tables.mline_styles.get(h) {
                    for el in &s.elements {
                        self.linetype(el.linetype);
                    }
                }
            }
            let new: Vec<Handle> = self
                .blocks
                .iter()
                .copied()
                .filter(|h| !seen_blocks.contains(h))
                .collect();
            if new.is_empty() {
                break;
            }
            for h in new {
                seen_blocks.insert(h);
                if let Some(b) = tables.blocks.get(h) {
                    for e in b.entities.iter() {
                        self.entity(e);
                    }
                }
            }
        }
        for h in self.layers.clone() {
            if let Some(l) = tables.layers.get(h) {
                self.linetypes.insert(l.linetype);
            }
        }
    }
}

fn entries<T: TableEntry>(table: &Table<T>, handles: &BTreeSet<Handle>) -> Vec<T> {
    handles
        .iter()
        .filter_map(|h| table.get(*h).cloned())
        .collect()
}

/// Copies entities of a space with a base point: the selected ones that
/// can be copied, in draw order, and the table entries they need.
/// Handles not in the space are passed over; refused in words when
/// nothing could be copied.
pub fn copy(
    drafting: &Drafting,
    space: &SpaceId,
    handles: &[Handle],
    base: P2,
) -> Result<Clip, String> {
    let store = drafting
        .space(space)
        .ok_or_else(|| "The drawing has no such space.".to_string())?;
    let mut picked: Vec<(DrawPos, Handle)> = handles
        .iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter_map(|h| store.position(*h).map(|p| (p, *h)))
        .collect();
    picked.sort();
    let mut needs = Needs::default();
    let mut entities = Vec::new();
    let mut left_out = 0;
    for (_, h) in picked {
        let Some(e) = store.get(h) else { continue };
        if !copied(&e.kind) {
            left_out += 1;
            continue;
        }
        needs.entity(e);
        entities.push(Entity::clone(e));
    }
    if entities.is_empty() {
        return Err(if left_out > 0 {
            "These entities cannot be copied.".to_string()
        } else {
            "Select the entities to copy.".to_string()
        });
    }
    let tables = &drafting.tables;
    needs.close(tables);
    let blocks = needs
        .blocks
        .iter()
        .filter_map(|h| tables.blocks.get(*h))
        .map(|b| ClipBlock {
            block: b.clone(),
            entities: b
                .entities
                .iter()
                .filter(|e| copied(&e.kind))
                .map(|e| e.as_ref().clone())
                .collect(),
        })
        .collect();
    let mm_per_unit = match space {
        SpaceId::Model => drafting.units().mm_per_unit(),
        SpaceId::Paper(_) => Some(1.0),
    };
    let context_data = context_objects_of(&drafting.objects, &entities);
    Ok(Clip {
        version: CLIP_VERSION,
        source: ClipSource::Drafting,
        mm_per_unit,
        base,
        entities,
        layers: entries(&tables.layers, &needs.layers),
        linetypes: entries(&tables.linetypes, &needs.linetypes),
        text_styles: entries(&tables.text_styles, &needs.text_styles),
        dim_styles: entries(&tables.dim_styles, &needs.dim_styles),
        blocks,
        mline_styles: entries(&tables.mline_styles, &needs.mline_styles),
        mleader_styles: entries(&tables.mleader_styles, &needs.mleader_styles),
        table_styles: entries(&tables.table_styles, &needs.table_styles),
        image_defs: entries(&tables.image_defs, &needs.image_defs),
        left_out,
        context_data,
    })
}

/// The lower left corner of the entities' extents (the origin for
/// entities without end alone).
pub fn lower_left(drafting: &Drafting, space: &SpaceId, handles: &[Handle]) -> P2 {
    let Some(store) = drafting.space(space) else {
        return [0.0, 0.0];
    };
    let rect: Option<Rect> = handles
        .iter()
        .filter_map(|h| store.get(*h))
        .filter_map(|e| e.extent().rect())
        .reduce(|a, b| a.union(&b));
    rect.map_or([0.0, 0.0], |r| r.min)
}

// --- Paste ------------------------------------------------------------------------

/// A table's entries by name without case, for the paste's lookups.
fn names<T: TableEntry>(table: &Table<T>) -> BTreeMap<String, Handle> {
    table
        .iter()
        .map(|e| (e.name().to_lowercase(), e.handle()))
        .collect()
}

/// The source's handles and what they became in the target.
#[derive(Default)]
struct Remap {
    map: BTreeMap<Handle, Handle>,
}

impl Remap {
    fn get(&self, h: Handle) -> Option<Handle> {
        self.map.get(&h).copied()
    }

    /// `h` remapped, or `fallback` when it was not copied.
    fn or(&self, h: Handle, fallback: Handle) -> Handle {
        self.get(h).unwrap_or(fallback)
    }

    fn opt(&self, h: Option<Handle>) -> Option<Handle> {
        h.and_then(|h| self.get(h))
    }

    fn linetype(&self, r: LinetypeRef) -> LinetypeRef {
        match r {
            LinetypeRef::Handle(h) => self
                .get(h)
                .map_or(LinetypeRef::ByLayer, LinetypeRef::Handle),
            other => other,
        }
    }
}

/// Merges the clip's entries of one table into the target's: an entry
/// the target has by name stays the target's; a missing one is added
/// with a new handle, `give` pointing its references at the target's.
/// Returns the source handles with what they became.
fn merge<T: TableEntry>(
    entries: &[T],
    target: &mut Table<T>,
    seed: &mut HandleSeed,
    remap: &Remap,
    give: impl Fn(&mut T, Handle, &Remap),
) -> Vec<(Handle, Handle)> {
    let by_name = names(target);
    let mut fresh = Vec::new();
    for entry in entries {
        if let Some(h) = by_name.get(&entry.name().to_lowercase()) {
            fresh.push((entry.handle(), *h));
            continue;
        }
        let handle = seed.next_handle();
        fresh.push((entry.handle(), handle));
        let mut copy = entry.clone();
        give(&mut copy, handle, remap);
        target.insert(copy);
    }
    fresh
}

/// A name free among `taken` for a copied anonymous block: its letters
/// (`*D`, `*U`, `*T`) and the first free number.
fn free_anonymous_name(name: &str, taken: &mut BTreeSet<String>) -> String {
    let prefix: String = name.chars().take_while(|c| !c.is_ascii_digit()).collect();
    let prefix = if prefix.is_empty() {
        "*U"
    } else {
        prefix.as_str()
    };
    let mut n = 1u64;
    loop {
        let candidate = format!("{prefix}{n}");
        if taken.insert(candidate.to_lowercase()) {
            return candidate;
        }
        n += 1;
    }
}

/// The target's entries a reference not copied falls back to.
struct Fallback {
    layer: Handle,
    text_style: Handle,
    dim_style: Handle,
}

/// An entity's annotative representations without the source's context
/// data objects: the writer makes new ones (mitcad#5015).
fn without_context_data(e: &mut Entity) {
    if let Some(a) = e.common.annotative.as_deref_mut() {
        for rep in &mut a.scales {
            rep.context = Handle::NONE;
            rep.moved = None;
        }
    }
}

/// Points an entity's references at the target's entries (`tables`) and
/// at the other pasted entities (`own`); gives its attributes new
/// handles; leaves out what other applications attached (MitCad's mark
/// of a sketch's construction geometry kept, mitcad#5190).
fn give_references(
    e: &mut Entity,
    tables: &Remap,
    own: &Remap,
    fallback: &Fallback,
    seed: &mut HandleSeed,
) {
    // A dimension's overrides of its style (ACAD's DSTYLE) go with it,
    // but those naming a table entry or block of the source (mitcad#4745).
    let overrides: Vec<(u16, DxfValue)> = if dimension_of(&e.kind).is_some() {
        style_overrides(&e.common.attached)
            .into_iter()
            .filter(|(code, _)| !(340..=349).contains(code))
            .collect()
    } else {
        Vec::new()
    };
    let c = &mut e.common;
    c.layer = tables.or(c.layer, fallback.layer);
    c.linetype = tables.linetype(c.linetype);
    if let PlotStyleRef::Handle(_) = c.plot_style {
        c.plot_style = PlotStyleRef::ByLayer;
    }
    // MitCad's mark of a sketch's construction geometry and center lines
    // goes with it (mitcad#5190), so that a copy taken from the drawing
    // goes back into a sketch as what it was.
    let sketch_mark: Vec<XData> = c
        .attached
        .xdata
        .iter()
        .filter(|x| x.app.eq_ignore_ascii_case(SKETCH_APP))
        .cloned()
        .collect();
    c.attached = Attached {
        xdata: sketch_mark,
        ..Attached::default()
    };
    for (code, value) in &overrides {
        set_override(&mut c.attached, *code, Some(value));
    }
    let text = |h: Handle| tables.or(h, fallback.text_style);
    let dim = |h: Handle| tables.or(h, fallback.dim_style);
    // Tied to the copies of what was copied with it; the rest let go.
    relink(&mut e.kind, |h| own.get(h));
    match &mut e.kind {
        EntityKind::Text(t) => t.style = text(t.style),
        EntityKind::AttDef(a) => a.text.style = text(a.text.style),
        EntityKind::MText(m) => m.style = text(m.style),
        EntityKind::Hatch(h) => {
            for l in &mut h.loops {
                l.sources = l.sources.iter().filter_map(|s| own.get(*s)).collect();
            }
            if h.loops.iter().all(|l| l.sources.is_empty()) {
                h.associative = false;
            }
        }
        EntityKind::Dimension(d) => {
            d.style = dim(d.style);
            d.block = tables.opt(d.block);
        }
        EntityKind::ArcDimension(d) => {
            d.dimension.style = dim(d.dimension.style);
            d.dimension.block = tables.opt(d.dimension.block);
        }
        EntityKind::Leader(l) => {
            l.style = dim(l.style);
            l.annotation = own.opt(l.annotation);
        }
        EntityKind::Tolerance(t) => t.style = dim(t.style),
        EntityKind::Insert(i) => {
            i.block = tables.or(i.block, Handle::NONE);
            for a in &mut i.attributes {
                a.handle = seed.next_handle();
                a.style = text(a.style);
            }
        }
        EntityKind::Image(i) => {
            i.definition = tables.or(i.definition, Handle::NONE);
            i.reactor = Handle::NONE;
        }
        EntityKind::MLine(m) => m.style = tables.or(m.style, m.style),
        EntityKind::MLeader(m) => {
            m.style = tables.or(m.style, m.style);
            m.arrow = tables.opt(m.arrow);
            match &mut m.content {
                MLeaderContent::Text { style, .. } => *style = text(*style),
                MLeaderContent::Block { block, .. } => *block = tables.or(*block, Handle::NONE),
                MLeaderContent::Nothing => {}
            }
        }
        EntityKind::Table(t) => {
            t.style = tables.or(t.style, t.style);
            t.block = tables.opt(t.block);
            for cell in &mut t.cells {
                cell.block = tables.opt(cell.block);
            }
        }
        _ => {}
    }
}

/// A copied block's entities with new handles, their references pointed
/// at the target's entries; an anonymous block's (drawn in its space's
/// coordinates) placed as its entity is.
fn block_entities(
    cb: &ClipBlock,
    anonymous: bool,
    remap: &Remap,
    fallback: &Fallback,
    seed: &mut HandleSeed,
    place: &Similarity,
) -> Result<Store<Entity>, String> {
    let mut inner = Remap::default();
    for e in &cb.entities {
        inner.map.insert(e.handle, seed.next_handle());
    }
    let mut entities = Vec::with_capacity(cb.entities.len());
    for e in &cb.entities {
        let mut copy = e.clone();
        copy.handle = inner.or(e.handle, Handle::NONE);
        give_references(&mut copy, remap, &inner, fallback, seed);
        if anonymous {
            copy.transform(place, false);
        }
        // A block's entities are written with context data of their own
        // (mitcad#5015).
        without_context_data(&mut copy);
        entities.push(copy);
    }
    Store::from_items(entities).map_err(|_| "The copied block holds an entity twice.".to_string())
}

/// Pastes a clip into a space with its base point at `at`: the table
/// entries it needs merged into the drawing's, the entities on top of the
/// space's draw order with new handles. Returns the new entities' handles
/// in draw order.
pub fn paste(
    drafting: &mut Drafting,
    space: &SpaceId,
    clip: &Clip,
    at: P2,
) -> Result<Vec<Handle>, String> {
    paste_with(drafting, space, clip, at, false)
}

/// [`paste`], but a named block the drawing has without entities, which
/// the clip's has, takes the clip's entities (`fill`): an external
/// reference's drawing loaded into a drawing read from a file, whose
/// dependent blocks the file names without their entities (mitcad#5192).
pub(crate) fn paste_with(
    drafting: &mut Drafting,
    space: &SpaceId,
    clip: &Clip,
    at: P2,
    fill: bool,
) -> Result<Vec<Handle>, String> {
    // Either source pastes alike: a sketch's clip holds entities
    // (mitcad#4754).
    if drafting.space(space).is_none() {
        return Err("The drawing has no such space.".to_string());
    }
    if clip.is_empty() {
        return Err("The clipboard holds no drafting entities.".to_string());
    }
    let target_mm = match space {
        SpaceId::Model => drafting.units().mm_per_unit(),
        SpaceId::Paper(_) => Some(1.0),
    };
    let factor = match (clip.mm_per_unit, target_mm) {
        (Some(from), Some(to)) if from > 0.0 && to > 0.0 => from / to,
        _ => 1.0,
    };
    // The base point to the insertion point, scaled by the units' ratio
    // about it: the modify commands' transform (mitcad#4741).
    let place =
        Similarity::scaling(clip.base, factor).then(&Similarity::translation(sub(at, clip.base)));

    let mut remap = Remap::default();
    let mut seed = drafting.seed;
    let mut pasted = Vec::new();
    let mut filled: Vec<Handle> = Vec::new();
    {
        let tables = drafting.tables_mut();
        let fresh = merge(
            &clip.linetypes,
            &mut tables.linetypes,
            &mut seed,
            &remap,
            |l, h, _| {
                l.handle = h;
                l.attached = Attached::default();
            },
        );
        remap.map.extend(fresh);
        let continuous = tables
            .linetypes
            .iter()
            .find(|l| l.name.eq_ignore_ascii_case("Continuous"))
            .map_or(Handle::NONE, |l| l.handle);
        let fresh = merge(
            &clip.layers,
            &mut tables.layers,
            &mut seed,
            &remap,
            |l, h, r| {
                l.handle = h;
                l.linetype = r.or(l.linetype, continuous);
                l.plot_style = Handle::NONE;
                l.attached = Attached::default();
            },
        );
        remap.map.extend(fresh);
        let fresh = merge(
            &clip.text_styles,
            &mut tables.text_styles,
            &mut seed,
            &remap,
            |s, h, _| {
                s.handle = h;
                s.attached = Attached::default();
            },
        );
        remap.map.extend(fresh);
        let fresh = merge(
            &clip.image_defs,
            &mut tables.image_defs,
            &mut seed,
            &remap,
            |d, h, _| {
                d.handle = h;
                d.attached = Attached::default();
            },
        );
        remap.map.extend(fresh);

        // Blocks: named ones by name, anonymous ones always new. Their
        // handles first, so that styles and other blocks can refer to
        // them.
        let mut block_names: BTreeSet<String> = tables
            .blocks
            .iter()
            .map(|b| b.name.to_lowercase())
            .collect();
        let by_name = names(&tables.blocks);
        let mut new_blocks: Vec<(&ClipBlock, Handle, String)> = Vec::new();
        let mut to_fill: Vec<(&ClipBlock, Handle)> = Vec::new();
        for cb in &clip.blocks {
            let b = &cb.block;
            if !b.anonymous
                && let Some(h) = by_name.get(&b.name.to_lowercase())
            {
                remap.map.insert(b.handle, *h);
                let empty = tables.blocks.get(*h).map(|t| t.entities.is_empty());
                if fill && empty == Some(true) && !cb.entities.is_empty() {
                    to_fill.push((cb, *h));
                }
                continue;
            }
            let handle = seed.next_handle();
            remap.map.insert(b.handle, handle);
            let name = if b.anonymous {
                free_anonymous_name(&b.name, &mut block_names)
            } else {
                block_names.insert(b.name.to_lowercase());
                b.name.clone()
            };
            new_blocks.push((cb, handle, name));
        }

        let text_fallback = tables.current_text_style;
        let fresh = merge(
            &clip.dim_styles,
            &mut tables.dim_styles,
            &mut seed,
            &remap,
            |s, h, r| {
                s.handle = h;
                s.text_style = r.or(s.text_style, text_fallback);
                s.arrow_block = r.opt(s.arrow_block);
                s.attached = Attached::default();
            },
        );
        remap.map.extend(fresh);
        let fresh = merge(
            &clip.mline_styles,
            &mut tables.mline_styles,
            &mut seed,
            &remap,
            |s, h, r| {
                s.handle = h;
                for el in &mut s.elements {
                    el.linetype = r.linetype(el.linetype);
                }
                s.attached = Attached::default();
            },
        );
        remap.map.extend(fresh);
        let fresh = merge(
            &clip.mleader_styles,
            &mut tables.mleader_styles,
            &mut seed,
            &remap,
            |s, h, r| {
                s.handle = h;
                s.arrow = r.opt(s.arrow);
                s.text_style = r.opt(s.text_style);
                s.block = r.opt(s.block);
                s.attached = Attached::default();
            },
        );
        remap.map.extend(fresh);
        let fresh = merge(
            &clip.table_styles,
            &mut tables.table_styles,
            &mut seed,
            &remap,
            |s, h, r| {
                s.handle = h;
                for c in &mut s.cells {
                    c.text_style = r.or(c.text_style, text_fallback);
                }
                s.attached = Attached::default();
            },
        );
        remap.map.extend(fresh);

        let fallback = Fallback {
            layer: tables.current_layer,
            text_style: tables.current_text_style,
            dim_style: tables.current_dim_style,
        };

        // The new blocks' entities with new handles.
        for (cb, handle, name) in new_blocks {
            let mut def = cb.block.clone();
            def.handle = handle;
            def.name = name;
            def.begin = Handle::NONE;
            def.end = Handle::NONE;
            def.record.retain(|g| !(330..=369).contains(&g.0));
            // Nothing of the source's, but which symbol of a library it is
            // (mitcad#6225).
            def.attached = crate::symbols::kept_marks(&cb.block.attached);
            let entities = block_entities(cb, def.anonymous, &remap, &fallback, &mut seed, &place)?;
            def.entities = entities;
            tables.blocks.insert(def);
        }
        // The drawing's empty blocks filled: their base point and entities
        // the clip's. A nested external reference's may be referred to
        // elsewhere in the drawing too; a dependent block is not.
        for (cb, handle) in to_fill {
            let entities = block_entities(cb, false, &remap, &fallback, &mut seed, &place)?;
            if let Some(def) = tables.blocks.get_mut(handle) {
                def.base = cb.block.base;
                def.entities = entities;
                if !def.xref_path.is_empty() {
                    filled.push(handle);
                }
            }
        }

        // The entities: their new handles first, so that references
        // between them follow.
        let mut own = Remap::default();
        for e in &clip.entities {
            own.map.insert(e.handle, seed.next_handle());
        }
        for e in &clip.entities {
            let mut copy = e.clone();
            copy.handle = own.or(e.handle, Handle::NONE);
            give_references(&mut copy, &remap, &own, &fallback, &mut seed);
            copy.transform(&place, false);
            pasted.push(copy);
        }
    }
    drafting.seed = seed;
    // The drawing's own references of an external reference filled follow
    // it.
    for h in filled {
        drafting.block_changed(h);
    }
    let mut handles = Vec::with_capacity(pasted.len());
    let mut tied = Vec::new();
    for mut e in pasted {
        drafting.paste_context_data(&mut e, &clip.context_data);
        drafting.place(&mut e);
        handles.push(e.handle);
        if dimension_of(&e.kind).is_some_and(|d| !d.links.is_empty()) {
            tied.push(e.handle);
        }
        if let Some(store) = drafting.space_mut(space) {
            store.push(e);
        }
    }
    for h in tied {
        link_sources(drafting, space, h);
    }
    Ok(handles)
}

#[cfg(test)]
#[path = "clipboard/tests.rs"]
mod tests;
