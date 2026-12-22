// SPDX-License-Identifier: MIT
//! Blocks (mitcad#4747): a block defined from entities of a space, block
//! references inserted (scaled, turned, in rectangular arrays) with their
//! attributes' values, the values edited, references exploded into the
//! block's entities, nested blocks, and a block edited in place.
//!
//! - **Definitions stay unexpanded:** a block's entities are in its
//!   definition once ([`BlockDef`], in the tables); a reference names it
//!   and keeps only its own place, scales, turn, array and attribute
//!   values. Ten thousand references are ten thousand small entities and
//!   one definition, and a change of the definition shows in every
//!   reference: the renderer, the snaps and Explode read the definition
//!   through each reference.
//! - **Attributes:** an attribute definition (`ATTDEF`) of a block asks
//!   for a value when the block is inserted (its prompt, its default); the
//!   reference keeps the value (`ATTRIB`, placed by the reference). A
//!   constant one has its value in the block. An invisible one is kept and
//!   not drawn.
//! - **Nested blocks:** a block may hold references of other blocks, never
//!   of itself (directly or through others: [`holds`]).
//! - **By block:** an entity of a block whose color, line type, line
//!   weight, transparency or plot style is by block takes the reference's,
//!   and one on layer `0` the reference's layer, as drawn
//!   (`layers::resolve`, the renderer) and when exploded (Explode keeps
//!   the look: [`Drafting::explode`]).
//! - **Edit in place** ([`Drafting::open_block_edit`],
//!   [`Drafting::close_block_edit`]): the block's entities are copied into
//!   the space where a reference shows them (or at the block's own
//!   coordinates), edited there with every drafting command, and put back
//!   into the definition on Save; the reference opened through is hidden
//!   and every other entity of the space drawn faded meanwhile. The state
//!   is the tables' [`BlockEdit`], saved with the drawing.
//! - After a definition changed, the references' extents (which the
//!   spatial index keeps) and their attributes follow it
//!   ([`Drafting::block_changed`]): the only step that looks at every
//!   reference of a space, and only when the definition's bounds or
//!   attribute definitions changed.
//!
//! The sketch's blocks (`core/sketch/src/block.rs`) gave the editor's
//! behaviour (a block opened in place and synchronised into every
//! instance on closing); unlike them, a drafting block is never copied
//! into its references.

pub use crate::transform::{Conformal, Placement, place_common, place_kind};

use std::collections::{BTreeMap, BTreeSet, HashSet};

use serde::{Deserialize, Serialize};

use mitcad_geom2d::geometry::P2;

use crate::entity::{
    Attrib, Color, Common, Entity, EntityKind, Insert, LinetypeRef, Lineweight, PlotStyleRef, Text,
    Transparency,
};
use crate::handle::{Handle, HandleSeed};
use crate::kinds::AttDef;
use crate::space::{Drafting, SpaceId};
use crate::store::{DrawPos, Store};
use crate::tables::{BlockDef, Tables};

/// The most copies of an arrayed reference Explode breaks it into.
pub const MAX_EXPLODED_COPIES: u64 = 10_000;

/// An attribute definition's modes (DXF 70): invisible.
pub const ATTRIBUTE_INVISIBLE: u8 = 1;
/// Constant: its value is in the block, references carry none.
pub const ATTRIBUTE_CONSTANT: u8 = 2;

/// What becomes of the entities a block is defined from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Originals {
    /// They stay as they are.
    Keep,
    /// They become a reference of the new block where they were.
    #[default]
    Convert,
    /// They are removed.
    Delete,
}

/// A block reference to insert.
#[derive(Clone, Debug, PartialEq)]
pub struct InsertSpec {
    pub block: Handle,
    pub at: P2,
    pub scale: [f64; 2],
    /// Radians, counter-clockwise.
    pub rotation: f64,
    pub columns: u32,
    pub rows: u32,
    pub column_spacing: f64,
    pub row_spacing: f64,
    /// The attributes' values by tag (any case); an attribute left out
    /// takes its definition's default.
    pub values: BTreeMap<String, String>,
}

impl InsertSpec {
    /// One reference at a point, scale 1, unturned.
    pub fn at(block: Handle, at: P2) -> InsertSpec {
        InsertSpec {
            block,
            at,
            scale: [1.0, 1.0],
            rotation: 0.0,
            columns: 1,
            rows: 1,
            column_spacing: 0.0,
            row_spacing: 0.0,
            values: BTreeMap::new(),
        }
    }
}

/// A block being edited in place: which block, in which space, through
/// which reference, and which entities of the space are its working copy.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BlockEdit {
    pub block: Handle,
    /// The paper space's key; None for the model space.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paper: Option<String>,
    /// The reference it was opened through (hidden while it is open);
    /// None when opened by its name, at the block's own coordinates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<Handle>,
    /// The map of the block's coordinates into the space's, as
    /// [`Placement::to_array`] gives it.
    pub placement: [f64; 6],
    /// The copies of the block's entities put into the space.
    pub working: Vec<Handle>,
    /// The first handle given out after opening: the space's entities from
    /// it on were drawn during the edit and belong to the block too.
    pub first_new: Handle,
    /// The space's chunk tokens when it was opened: only chunks with
    /// another token can hold entities drawn since (this session's; after
    /// reading the design every chunk is looked at).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chunks: Vec<u64>,
    /// An external reference edited in place (mitcad#5215): its file,
    /// which Close Reference writes back; None for a block of the drawing.
    /// While it is open the rest of the drawing is locked
    /// ([`BlockEdit::locks`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xref: Option<crate::xref::edit::XrefEdit>,
}

impl BlockEdit {
    /// Whether it locks an entity of the drawing: while an external
    /// reference is edited in place, every entity that is not part of it
    /// (mitcad#5215).
    pub fn locks(&self, handle: Handle) -> bool {
        self.xref.is_some() && !self.is_working(handle)
    }

    /// The space it edits in.
    pub fn space(&self) -> SpaceId {
        match &self.paper {
            None => SpaceId::Model,
            Some(key) => SpaceId::Paper(key.clone()),
        }
    }

    pub fn placement(&self) -> Placement {
        Placement::of_array(self.placement)
    }

    /// Whether an entity of its space is part of the block being edited.
    pub fn is_working(&self, handle: Handle) -> bool {
        handle >= self.first_new || self.working.contains(&handle)
    }
}

/// Why a name cannot be a block's (the other block of that name is
/// `own`'s when renaming), in words.
pub fn check_block_name(tables: &Tables, name: &str, own: Option<Handle>) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("A block needs a name.".to_string());
    }
    if name.chars().count() > 255 {
        return Err("A block's name has at most 255 letters.".to_string());
    }
    if name.starts_with('*') {
        return Err("A block's name cannot start with *.".to_string());
    }
    if name
        .chars()
        .any(|c| "<>/\\\":;?*|,=`".contains(c) || c.is_control())
    {
        return Err("A block's name cannot have any of < > / \\ \" : ; ? * | , = `.".to_string());
    }
    if let Some(other) = tables.blocks.by_name(name)
        && Some(other.handle) != own
    {
        return Err("The drawing has a block of that name already.".to_string());
    }
    Ok(())
}

/// A block's attribute definitions whose values references carry (not
/// constant), in draw order.
pub fn attribute_defs(block: &BlockDef) -> Vec<&AttDef> {
    block
        .entities
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::AttDef(a) if a.modes & ATTRIBUTE_CONSTANT == 0 => Some(&**a),
            _ => None,
        })
        .collect()
}

/// The tags of a block's attribute definitions whose values references
/// carry, in draw order.
fn attribute_tags(block: &BlockDef) -> Vec<String> {
    attribute_defs(block)
        .iter()
        .map(|d| d.tag.to_lowercase())
        .collect()
}

/// The blocks a block holds references of, directly.
pub fn held_blocks(block: &BlockDef) -> BTreeSet<Handle> {
    block
        .entities
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Insert(i) => Some(i.block),
            _ => None,
        })
        .collect()
}

/// Whether block `outer` is `inner` or holds references of it, directly
/// or through other blocks.
pub fn holds(tables: &Tables, outer: Handle, inner: Handle) -> bool {
    let mut seen = HashSet::new();
    let mut todo = vec![outer];
    while let Some(b) = todo.pop() {
        if b == inner {
            return true;
        }
        if !seen.insert(b) {
            continue;
        }
        if let Some(def) = tables.blocks.get(b) {
            todo.extend(held_blocks(def));
        }
    }
    false
}

/// A block by its name (any case) or its handle in hexadecimal digits.
pub fn block_named(tables: &Tables, text: &str) -> Option<Handle> {
    if let Some(b) = tables.blocks.by_name(text.trim()) {
        return Some(b.handle);
    }
    Handle::parse_hex(text.trim()).filter(|h| tables.blocks.contains(*h))
}

/// The topmost block reference of a space whose extent holds a point.
pub fn reference_at(store: &Store<Entity>, at: P2) -> Option<Handle> {
    store
        .pick_all(at, 0.0)
        .into_iter()
        .filter(|p| {
            store
                .get(p.handle)
                .is_some_and(|e| matches!(e.kind, EntityKind::Insert(_)))
        })
        .max_by_key(|p| p.at)
        .map(|p| p.handle)
}

/// Whether an entity's layer is locked.
fn locked(tables: &Tables, layer: Handle) -> bool {
    tables.layers.get(layer).is_some_and(|l| l.locked)
}

/// An entity of a block as a reference draws it: on the reference's layer
/// when on layer `0`, its by-block properties the reference's.
pub fn inherit(child: &Common, parent: &Common, layer0: Option<Handle>) -> Common {
    let mut c = child.clone();
    if Some(c.layer) == layer0 {
        c.layer = parent.layer;
    }
    if c.color == Color::ByBlock {
        c.color = parent.color;
    }
    if c.linetype == LinetypeRef::ByBlock {
        c.linetype = parent.linetype;
    }
    if c.lineweight == Lineweight::ByBlock {
        c.lineweight = parent.lineweight;
    }
    if c.transparency == Transparency::ByBlock {
        c.transparency = parent.transparency;
    }
    if c.plot_style == PlotStyleRef::ByBlock {
        c.plot_style = parent.plot_style;
    }
    c
}

/// Gives an entity and what it owns (a reference's attributes, an unknown
/// entity's records) new handles.
fn renew(e: &mut Entity, seed: &mut HandleSeed) {
    e.handle = seed.next_handle();
    match &mut e.kind {
        EntityKind::Insert(i) => {
            for a in &mut i.attributes {
                a.handle = seed.next_handle();
            }
        }
        EntityKind::Unknown(raw) => {
            for f in &mut raw.followers {
                if !f.handle.is_none() {
                    f.handle = seed.next_handle();
                }
            }
        }
        _ => {}
    }
}

/// An attribute's value placed by a reference's map.
fn attrib_of(def: &AttDef, value: String, m: &Placement, handle: Handle) -> Attrib {
    let scale = m
        .conformal()
        .map_or_else(|| m.determinant().abs().sqrt(), |k| k.scale);
    Attrib {
        handle,
        tag: def.tag.clone(),
        text: value,
        at: m.apply(def.text.at),
        height: def.text.height * scale,
        rotation: m.angle(def.text.rotation),
        style: def.text.style,
        invisible: def.modes & ATTRIBUTE_INVISIBLE != 0,
    }
}

/// A constant attribute definition as the text it shows.
fn constant_text(a: &AttDef) -> Text {
    a.text.clone()
}

impl Drafting {
    /// The block being edited in place, if any.
    pub fn block_edit(&self) -> Option<&BlockEdit> {
        self.tables.block_edit.as_ref()
    }

    /// Defines a block named `name` from entities of a space, its base
    /// point `base` (the point a reference is placed by), the entities in
    /// their draw order. The originals stay, become a reference of the new
    /// block at `base`, or are removed. Returns the block's handle and the
    /// reference made.
    pub fn define_block(
        &mut self,
        space: &SpaceId,
        name: &str,
        base: P2,
        handles: &[Handle],
        originals: Originals,
    ) -> Result<(Handle, Option<Handle>), String> {
        check_block_name(&self.tables, name, None)?;
        if !base.iter().all(|v| v.is_finite()) {
            return Err("The base point is not a point.".to_string());
        }
        if handles.is_empty() {
            return Err("Select the entities of the block.".to_string());
        }
        let store = self
            .space(space)
            .ok_or_else(|| "The drawing has no such space.".to_string())?;
        let mut picked: Vec<(DrawPos, Entity)> = Vec::with_capacity(handles.len());
        let mut seen = HashSet::new();
        for h in handles {
            if !seen.insert(*h) {
                continue;
            }
            let (Some(e), Some(pos)) = (store.get(*h), store.position(*h)) else {
                return Err("An entity selected is not in this space.".to_string());
            };
            picked.push((pos, (**e).clone()));
        }
        if originals != Originals::Keep
            && picked
                .iter()
                .any(|(_, e)| locked(&self.tables, e.common.layer))
        {
            return Err(
                "An entity selected is on a locked layer: unlock its layer, or keep the \
                 entities as they are."
                    .to_string(),
            );
        }
        picked.sort_by_key(|(pos, _)| *pos);
        let block = self.next_handle();
        let mut def = BlockDef::new(block, name, base);
        let taken: HashSet<Handle> = picked.iter().map(|(_, e)| e.handle).collect();
        let mut renamed: BTreeMap<Handle, Handle> = BTreeMap::new();
        let mut made = Vec::with_capacity(picked.len());
        for (_, mut e) in picked {
            // The entities leaving the space keep their handles; copies
            // get new ones.
            if originals == Originals::Keep {
                let old = e.handle;
                renew(&mut e, &mut self.seed);
                self.copy_context_data(&mut e);
                e.common.attached.reactors.clear();
                renamed.insert(old, e.handle);
            }
            made.push(e);
        }
        for mut e in made {
            // A dimension in the block stays tied only to what the block
            // takes with it (mitcad#4745).
            crate::dimension::follow::relink(&mut e.kind, |h| {
                if originals == Originals::Keep {
                    renamed.get(&h).copied()
                } else {
                    taken.contains(&h).then_some(h)
                }
            });
            def.attributes |= matches!(e.kind, EntityKind::AttDef(_));
            def.entities.push(e);
        }
        self.tables_mut().blocks.insert(def);
        if originals == Originals::Keep {
            return Ok((block, None));
        }
        if let Some(store) = self.space_mut(space) {
            store.remove_many(handles);
        }
        crate::dimension::follow::let_go(self, space, &taken);
        if originals == Originals::Delete {
            return Ok((block, None));
        }
        let common = self.new_common();
        let reference = self.insert_block(space, common, &InsertSpec::at(block, base))?;
        Ok((block, Some(reference)))
    }

    /// Inserts a block reference (or an array of them) on top of a space's
    /// draw order, with its attributes' values. Returns its handle.
    pub fn insert_block(
        &mut self,
        space: &SpaceId,
        common: Common,
        spec: &InsertSpec,
    ) -> Result<Handle, String> {
        let def = self
            .tables
            .blocks
            .get(spec.block)
            .ok_or_else(|| "The drawing has no such block.".to_string())?;
        if !spec.at.iter().all(|v| v.is_finite()) {
            return Err("The insertion point is not a point.".to_string());
        }
        if !spec.scale.iter().all(|s| s.is_finite() && *s != 0.0) {
            return Err("A block's scale is a number other than 0.".to_string());
        }
        if !spec.rotation.is_finite()
            || !spec.column_spacing.is_finite()
            || !spec.row_spacing.is_finite()
        {
            return Err("The rotation and the spacings are numbers.".to_string());
        }
        if spec.columns == 0 || spec.rows == 0 {
            return Err("An array has at least one column and one row.".to_string());
        }
        if self.space(space).is_none() {
            return Err("The drawing has no such space.".to_string());
        }
        let defs = attribute_defs(def);
        for tag in spec.values.keys() {
            if !defs.iter().any(|d| d.tag.eq_ignore_ascii_case(tag)) {
                return Err("The block has no attribute of a tag given.".to_string());
            }
        }
        let mut insert = Insert {
            block: spec.block,
            at: spec.at,
            scale: spec.scale,
            rotation: spec.rotation,
            columns: spec.columns,
            rows: spec.rows,
            column_spacing: spec.column_spacing,
            row_spacing: spec.row_spacing,
            attributes: Vec::new(),
            extent: None,
        };
        let m = Placement::of_insert(&insert, def.base, 0, 0);
        let wanted: Vec<(AttDef, String)> = defs
            .into_iter()
            .map(|d| {
                let value = spec
                    .values
                    .iter()
                    .find(|(tag, _)| tag.eq_ignore_ascii_case(&d.tag))
                    .map_or_else(|| d.text.text.clone(), |(_, v)| v.clone());
                (d.clone(), value)
            })
            .collect();
        let handle = self.next_handle();
        for (d, value) in wanted {
            let h = self.next_handle();
            insert.attributes.push(attrib_of(&d, value, &m, h));
        }
        let mut entity = Entity::new(handle, common, EntityKind::Insert(insert));
        self.place(&mut entity);
        self.space_mut(space)
            .ok_or_else(|| "The drawing has no such space.".to_string())?
            .push(entity);
        Ok(handle)
    }

    /// Sets attribute values of a block reference by tag (any case).
    pub fn set_attributes(
        &mut self,
        space: &SpaceId,
        handle: Handle,
        values: &BTreeMap<String, String>,
    ) -> Result<(), String> {
        let store = self
            .space(space)
            .ok_or_else(|| "The drawing has no such space.".to_string())?;
        let e = store
            .get(handle)
            .ok_or_else(|| "The block reference is not in this space.".to_string())?;
        let EntityKind::Insert(insert) = &e.kind else {
            return Err("Only a block reference has attributes.".to_string());
        };
        if locked(&self.tables, e.common.layer) {
            return Err("The block reference is on a locked layer.".to_string());
        }
        for tag in values.keys() {
            if !insert
                .attributes
                .iter()
                .any(|a| a.tag.eq_ignore_ascii_case(tag))
            {
                return Err("The block reference has no attribute of a tag given.".to_string());
            }
        }
        if let Some(store) = self.space_mut(space) {
            store.modify(handle, |e| {
                if let EntityKind::Insert(i) = &mut e.kind {
                    for a in &mut i.attributes {
                        if let Some((_, v)) =
                            values.iter().find(|(t, _)| t.eq_ignore_ascii_case(&a.tag))
                        {
                            a.text = v.clone();
                        }
                    }
                }
            });
        }
        Ok(())
    }

    /// Explodes block references of a space into their blocks' entities,
    /// placed where the references show them (every copy of an array),
    /// keeping the look: an entity on layer `0` goes onto the reference's
    /// layer and by-block properties become the reference's; the
    /// attributes' values become texts, constant ones too, and the
    /// attribute definitions are left out. Each reference's entities take
    /// its place in the draw order. Returns their handles. Refused, with
    /// nothing changed, when one of them cannot be exploded.
    pub fn explode(&mut self, space: &SpaceId, handles: &[Handle]) -> Result<Vec<Handle>, String> {
        if handles.is_empty() {
            return Err("Select the block references to explode.".to_string());
        }
        let mut groups: Vec<(Handle, Vec<Entity>)> = Vec::new();
        for h in handles {
            if groups.iter().any(|(g, _)| g == h) {
                continue;
            }
            groups.push((*h, self.exploded(space, *h)?));
        }
        let mut out = Vec::new();
        for (reference, made) in groups {
            let mut placed = Vec::with_capacity(made.len());
            for mut e in made {
                renew(&mut e, &mut self.seed);
                self.copy_context_data(&mut e);
                self.place(&mut e);
                out.push(e.handle);
                placed.push(e);
            }
            let handles: Vec<Handle> = placed.iter().map(|e| e.handle).collect();
            let store = self
                .space_mut(space)
                .ok_or_else(|| "The drawing has no such space.".to_string())?;
            store.extend(placed);
            let mut anchor = reference;
            for h in handles {
                store.move_next_to(h, anchor, true);
                anchor = h;
            }
            store.remove(reference);
        }
        Ok(out)
    }

    /// The entities a block reference of a space explodes into, not added
    /// yet (their handles none).
    fn exploded(&self, space: &SpaceId, h: Handle) -> Result<Vec<Entity>, String> {
        let store = self
            .space(space)
            .ok_or_else(|| "The drawing has no such space.".to_string())?;
        let layer0 = self.tables.layers.by_name("0").map(|l| l.handle);
        let e = store
            .get(h)
            .ok_or_else(|| "An entity selected is not in this space.".to_string())?;
        let EntityKind::Insert(insert) = &e.kind else {
            return Err(
                "Only block references can be exploded: the selection has other entities."
                    .to_string(),
            );
        };
        if locked(&self.tables, e.common.layer) {
            return Err("A block reference selected is on a locked layer.".to_string());
        }
        let def = self.tables.blocks.get(insert.block).ok_or_else(|| {
            "A block reference selected names a block the drawing does not have.".to_string()
        })?;
        let columns = insert.columns.max(1);
        let rows = insert.rows.max(1);
        if u64::from(columns) * u64::from(rows) > MAX_EXPLODED_COPIES {
            return Err(
                "An array of more than 10 000 copies of a block is not exploded.".to_string(),
            );
        }
        let mut made: Vec<Entity> = Vec::new();
        for col in 0..columns {
            for row in 0..rows {
                let m = Placement::of_insert(insert, def.base, col, row);
                for be in def.entities.iter() {
                    let kind = match &be.kind {
                        EntityKind::AttDef(a) if a.modes & ATTRIBUTE_CONSTANT == 0 => continue,
                        EntityKind::AttDef(a) if a.modes & ATTRIBUTE_INVISIBLE != 0 => {
                            continue;
                        }
                        EntityKind::AttDef(a) => EntityKind::Text(constant_text(a)),
                        other => other.clone(),
                    };
                    let mut kind = place_kind(&kind, &m)?;
                    // A dimension let out of its block follows nothing: what
                    // it was tied to stays in the block (mitcad#4745).
                    crate::dimension::follow::relink(&mut kind, |_| None);
                    let mut common = inherit(&be.common, &e.common, layer0);
                    place_common(&mut common, &m);
                    made.push(Entity::new(Handle::NONE, common, kind));
                }
            }
        }
        // The reference's own attributes: placed already.
        for a in insert.attributes.iter().filter(|a| !a.invisible) {
            let mut common = e.common.clone();
            common.attached = Default::default();
            made.push(Entity::new(
                Handle::NONE,
                common,
                EntityKind::Text(Text {
                    at: a.at,
                    align_at: None,
                    height: a.height,
                    text: a.text.clone(),
                    rotation: a.rotation,
                    width_factor: 1.0,
                    oblique: 0.0,
                    style: a.style,
                    halign: 0,
                    valign: 0,
                    flags: 0,
                }),
            ));
        }
        Ok(made)
    }

    /// Opens a block for editing in place: through a reference of a space
    /// (`reference`, its block's entities copied where it shows them; the
    /// reference hidden meanwhile) or by the block's handle alone (copied
    /// at the block's own coordinates into `space`).
    pub fn open_block_edit(
        &mut self,
        space: &SpaceId,
        reference: Option<Handle>,
        block: Option<Handle>,
    ) -> Result<(), String> {
        if let Some(edit) = self.block_edit() {
            return Err(if edit.xref.is_some() {
                crate::xref::edit::CLOSE_FIRST.to_string()
            } else {
                "A block is being edited already: save or discard it first.".to_string()
            });
        }
        let store = self
            .space(space)
            .ok_or_else(|| "The drawing has no such space.".to_string())?;
        let (block, placement) = match (reference, block) {
            (Some(r), _) => {
                let e = store
                    .get(r)
                    .ok_or_else(|| "The block reference is not in this space.".to_string())?;
                let EntityKind::Insert(insert) = &e.kind else {
                    return Err("Select a block reference.".to_string());
                };
                let def = self.tables.blocks.get(insert.block).ok_or_else(|| {
                    "The reference names a block the drawing does not have.".to_string()
                })?;
                (insert.block, Placement::of_insert(insert, def.base, 0, 0))
            }
            (None, Some(b)) if self.tables.blocks.contains(b) => (b, Placement::IDENTITY),
            _ => return Err("The drawing has no such block.".to_string()),
        };
        // An external reference is edited with Edit Reference (mitcad#5215),
        // which writes it back into its file.
        if let Some(def) = self.tables.blocks.get(block)
            && crate::xref::is_xref(def)
        {
            return Err(format!(
                "{} is an external reference: edit it with Edit Reference, which saves it \
                 back into its drawing file.",
                def.name
            ));
        }
        self.open_edit_at(space, block, placement, reference)
    }

    /// Opens a block for editing in place in `space`, its entities placed
    /// by `placement` (through `reference`, hidden meanwhile, when given).
    pub(crate) fn open_edit_at(
        &mut self,
        space: &SpaceId,
        block: Handle,
        placement: Placement,
        reference: Option<Handle>,
    ) -> Result<(), String> {
        if placement.inverse().is_none() {
            return Err("A block reference scaled to nothing cannot be edited.".to_string());
        }
        let def = self
            .tables
            .blocks
            .get(block)
            .ok_or_else(|| "The drawing has no such block.".to_string())?;
        let mut copies = Vec::with_capacity(def.entities.len());
        for e in def.entities.iter() {
            let kind = place_kind(&e.kind, &placement)?;
            let mut common = e.common.clone();
            place_common(&mut common, &placement);
            copies.push(Entity::new(Handle::NONE, common, kind));
        }
        let mut working = Vec::with_capacity(copies.len());
        let mut placed = Vec::with_capacity(copies.len());
        for mut e in copies {
            renew(&mut e, &mut self.seed);
            self.copy_context_data(&mut e);
            self.place(&mut e);
            working.push(e.handle);
            placed.push(e);
        }
        let store = self
            .space_mut(space)
            .ok_or_else(|| "The drawing has no such space.".to_string())?;
        store.extend(placed);
        let chunks = store.chunk_tokens().iter().map(|t| t.value()).collect();
        let first_new = self.seed.peek();
        self.tables_mut().block_edit = Some(BlockEdit {
            block,
            paper: match space {
                SpaceId::Model => None,
                SpaceId::Paper(key) => Some(key.clone()),
            },
            reference,
            placement: placement.to_array(),
            working,
            first_new,
            chunks,
            xref: None,
        });
        Ok(())
    }

    /// The entities of the space a block edit works on, in draw order: its
    /// working copies still there and those drawn since it opened.
    pub(crate) fn edit_entities(&self, edit: &BlockEdit) -> Vec<Handle> {
        let Some(store) = self.space(&edit.space()) else {
            return Vec::new();
        };
        let known: HashSet<u64> = edit.chunks.iter().copied().collect();
        let mut taken: Vec<(DrawPos, Handle)> = edit
            .working
            .iter()
            .filter_map(|h| store.position(*h).map(|p| (p, *h)))
            .collect();
        for chunk in store.chunks() {
            if known.contains(&chunk.token().value()) {
                continue;
            }
            for e in chunk.items() {
                if e.handle >= edit.first_new
                    && let Some(p) = store.position(e.handle)
                {
                    taken.push((p, e.handle));
                }
            }
        }
        taken.sort();
        taken.dedup();
        taken.into_iter().map(|(_, h)| h).collect()
    }

    /// Closes the block being edited in place: with `save`, its working
    /// entities (the copies as edited, and what was drawn in the space
    /// since it opened) become the block's entities, mapped back into its
    /// coordinates, and every reference follows; without, the definition
    /// stays as it was. Either way the working entities leave the space.
    /// Returns the block's handle. An external reference edited in place is
    /// closed with Close Reference (mitcad#5215).
    pub fn close_block_edit(&mut self, save: bool) -> Result<Handle, String> {
        if self.block_edit().is_some_and(|e| e.xref.is_some()) {
            return Err(
                "An external reference is edited in place: close it with Close Reference."
                    .to_string(),
            );
        }
        self.close_edit(save)
    }

    /// [`Drafting::close_block_edit`] for a block or an external reference.
    pub(crate) fn close_edit(&mut self, save: bool) -> Result<Handle, String> {
        let edit = self
            .block_edit()
            .cloned()
            .ok_or_else(|| "No block is being edited.".to_string())?;
        let space = edit.space();
        let handles = self.edit_entities(&edit);
        // Whether the references must follow: the block's bounds or its
        // attribute definitions changed.
        let mut follow = false;
        if save {
            let back = edit.placement().inverse().ok_or_else(|| {
                "A block reference scaled to nothing cannot be edited.".to_string()
            })?;
            let store = self
                .space(&space)
                .ok_or_else(|| "The drawing has no such space.".to_string())?;
            let mut entities = Vec::with_capacity(handles.len());
            for h in &handles {
                let Some(e) = store.get(*h) else { continue };
                if let EntityKind::Insert(i) = &e.kind
                    && holds(&self.tables, i.block, edit.block)
                {
                    return Err(
                        "A block cannot hold a reference of itself, directly or through \
                         another block."
                            .to_string(),
                    );
                }
                let kind = place_kind(&e.kind, &back)?;
                let mut common = e.common.clone();
                place_common(&mut common, &back);
                entities.push(Entity::new(e.handle, common, kind));
            }
            for e in &mut entities {
                self.place(e);
            }
            let attributes = entities
                .iter()
                .any(|e| matches!(e.kind, EntityKind::AttDef(_)));
            let mut store = Store::new();
            store.extend(entities);
            if let Some(def) = self.tables_mut().blocks.get_mut(edit.block) {
                let before = (def.entities.bounds(), attribute_tags(def));
                def.entities = store;
                def.attributes = attributes;
                follow = before != (def.entities.bounds(), attribute_tags(def));
            }
        }
        if let Some(store) = self.space_mut(&space) {
            store.remove_many(&handles);
        }
        self.tables_mut().block_edit = None;
        if follow {
            self.block_changed(edit.block);
        }
        Ok(edit.block)
    }

    /// Makes the references follow a block whose entities changed: the
    /// extents of the references of it and of every block holding it, in
    /// the spaces and in the blocks (innermost first), and the attributes
    /// of its own references (a new attribute definition's value added
    /// with its default, a removed one's dropped, the others' values
    /// kept). Looks at every entity of each space once.
    pub fn block_changed(&mut self, block: Handle) {
        // The blocks whose look changed: it and those holding it.
        let mut affected: BTreeSet<Handle> = BTreeSet::from([block]);
        loop {
            let more: Vec<Handle> = self
                .tables
                .blocks
                .iter()
                .filter(|b| !affected.contains(&b.handle))
                .filter(|b| held_blocks(b).iter().any(|h| affected.contains(h)))
                .map(|b| b.handle)
                .collect();
            if more.is_empty() {
                break;
            }
            affected.extend(more);
        }
        // Innermost first: a block once every affected block it holds is
        // done.
        let mut done: BTreeSet<Handle> = BTreeSet::from([block]);
        let mut order: Vec<Handle> = Vec::new();
        while done.len() < affected.len() {
            let next: Vec<Handle> = affected
                .iter()
                .filter(|b| !done.contains(b))
                .filter(|b| {
                    self.tables.blocks.get(**b).is_some_and(|def| {
                        held_blocks(def)
                            .iter()
                            .all(|h| !affected.contains(h) || done.contains(h))
                    })
                })
                .copied()
                .collect();
            if next.is_empty() {
                // A cycle a file brought: what is left as it is.
                break;
            }
            done.extend(next.iter().copied());
            order.extend(next);
        }
        let mut seed = self.seed;
        for b in order {
            let Some(def) = self.tables.blocks.get(b) else {
                continue;
            };
            let changes = self.reference_changes(&def.entities, &affected, block, &mut seed);
            if changes.is_empty() {
                continue;
            }
            if let Some(def) = self.tables_mut().blocks.get_mut(b) {
                apply_changes(&mut def.entities, changes);
            }
        }
        let model = self.reference_changes(&self.model, &affected, block, &mut seed);
        apply_changes(&mut self.model, model);
        let keys: Vec<String> = self.papers.keys().cloned().collect();
        for key in keys {
            let Some(store) = self.papers.get(&key) else {
                continue;
            };
            let changes = self.reference_changes(store, &affected, block, &mut seed);
            if let Some(store) = self.papers.get_mut(&key) {
                apply_changes(store, changes);
            }
        }
        self.seed = seed;
    }

    /// The references of a store that follow the changed blocks, as they
    /// become.
    fn reference_changes(
        &self,
        store: &Store<Entity>,
        affected: &BTreeSet<Handle>,
        changed: Handle,
        seed: &mut HandleSeed,
    ) -> Vec<Entity> {
        let Some(def) = self.tables.blocks.get(changed) else {
            return Vec::new();
        };
        let defs = attribute_defs(def);
        let mut out = Vec::new();
        for e in store.iter() {
            let EntityKind::Insert(i) = &e.kind else {
                continue;
            };
            if !affected.contains(&i.block) {
                continue;
            }
            let mut insert = i.clone();
            if i.block == changed {
                let m = Placement::of_insert(i, def.base, 0, 0);
                let mut attributes = Vec::with_capacity(defs.len());
                for d in &defs {
                    match i
                        .attributes
                        .iter()
                        .find(|a| a.tag.eq_ignore_ascii_case(&d.tag))
                    {
                        Some(a) => attributes.push(a.clone()),
                        None => attributes.push(attrib_of(
                            d,
                            d.text.text.clone(),
                            &m,
                            seed.next_handle(),
                        )),
                    }
                }
                insert.attributes = attributes;
            }
            // Its extent and what a clip shows (mitcad#5314) worked out
            // again; what else the entity keeps stays.
            let mut changed = (**e).clone();
            changed.kind = EntityKind::Insert(insert);
            self.place(&mut changed);
            if changed != **e {
                out.push(changed);
            }
        }
        out
    }
}

/// Puts the changed references into their store, each chunk edited once.
fn apply_changes(store: &mut Store<Entity>, changes: Vec<Entity>) {
    if changes.is_empty() {
        return;
    }
    let handles: Vec<Handle> = changes.iter().map(|e| e.handle).collect();
    let mut by_handle: BTreeMap<Handle, Entity> =
        changes.into_iter().map(|e| (e.handle, e)).collect();
    store.modify_many(&handles, |e| {
        if let Some(new) = by_handle.remove(&e.handle) {
            *e = new;
        }
    });
}

/// Blocks of another drawing file, copied in for Insert (mitcad#5810).
pub mod import;

#[cfg(test)]
mod tests;
