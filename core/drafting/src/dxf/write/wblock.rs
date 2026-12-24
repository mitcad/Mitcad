// SPDX-License-Identifier: MIT
//! Write Block (mitcad#5223): a block, objects of a space or the entire
//! drawing as a drawing of its own, with only the table entries, blocks,
//! styles, image definitions, scales and named objects its entities use.
//!
//! - **Block:** the block's entities in the model space, moved so that its
//!   base point is the origin; the block itself is not one of the new
//!   drawing's blocks (its entities' handles are the model space's, a
//!   strict reader's "Bad handle: already in use", mitcad#5033).
//! - **Objects:** entities of one space, in their draw order, moved so
//!   that the base point is the origin; viewports are no objects of a
//!   drawing of its own and are left out.
//! - **Entire drawing:** the model space as it is.
//!
//! The drawing's header and units go with it (its base point, `$INSBASE`,
//! is the origin for a block and for objects, which are moved there).
//! What the entities use is what Purge keeps ([`crate::purge`]): their
//! layers, line types, styles, blocks (nested too) and groups, and the
//! entries a DXF file needs (layer `0`, `ByLayer`, `ByBlock`,
//! `Continuous`, the styles named `Standard`); an external reference
//! stays when an entity shows it, its path made relative to the new
//! file's folder where it can be. The image and PDF underlay definitions,
//! which Purge leaves, are those the images and underlays written (and
//! those of the blocks they show) name (mitcad#5322). The current layer
//! and styles stay current when they stay; else the new file's are `0`
//! and `Standard`. The annotation scales are those the scale
//! representations of the entities written and of the blocks they show,
//! and `$CANNOSCALE`, name.
//!
//! The objects the entities and the entries own (their extension
//! dictionaries with what is under them) go with them, their extended
//! data too (the writer registers only the applications of what it
//! writes); the annotative context data the writer makes again for the
//! new file, and objects owned by what does not go (the layouts, the
//! named object dictionary, plot styles) stay behind. The reactors of
//! the entities, the objects and the table entries keep only what is
//! written (a group's and an image definition's dictionary is the new
//! file's). A dimension's ties, a hatch's boundary sources and a
//! leader's annotation keep only the entities written; a block
//! reference moved to the origin has its extent there.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

use mitcad_geom2d::geometry::P2;

use super::orphans::owner_of;
use super::{
    DxfVersion, LeftOut, WriteOptions, dict_entries, in_version, regions_left_out, write_bytes,
    written_version,
};
use crate::clipboard::Needs;
use crate::entity::{Entity, EntityKind};
use crate::handle::Handle;
use crate::purge::{PurgeOptions, purge};
use crate::raw::{Attached, RawGroup, RawObject};
use crate::space::{Drafting, SpaceId};
use crate::store::Store;
use crate::tables::{Table, TableEntry};
use crate::transform::Similarity;
use crate::xref::{is_xref, resolved, stored_path};

/// What Write Block writes.
#[derive(Clone, Debug, PartialEq)]
pub enum WblockSource {
    /// A block definition, by handle.
    Block(Handle),
    /// Entities of a space, `base` the point that becomes the origin.
    Objects {
        space: SpaceId,
        handles: Vec<Handle>,
        base: P2,
    },
    /// The model space.
    Entire,
}

/// The folders external references' paths are read against and written
/// against: the design's (where the drawing's stored paths start) and the
/// new file's. Without the new file's folder the paths are written as
/// the drawing stores them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WblockPaths {
    pub design: Option<PathBuf>,
    pub folder: Option<PathBuf>,
}

/// The dictionary entry of an entity's context data (its annotative
/// representations' objects), which the writer makes again.
const CONTEXT_MANAGER: &str = "AcDbContextDataManager";

/// A source as a drawing of its own (see the module).
pub fn wblock_drawing(
    d: &Drafting,
    source: &WblockSource,
    paths: &WblockPaths,
) -> Result<Drafting, String> {
    let (mut entities, moved_to_origin) = source_entities(d, source)?;
    let mut tables = (*d.tables).clone();
    if let WblockSource::Block(block) = source {
        tables.blocks.remove(*block);
    }
    // Plot styles are objects of the file, which do not go: the layers
    // take the new file's default.
    let layers: Vec<Handle> = tables.layers.handles().collect();
    for h in layers {
        if let Some(layer) = tables.layers.get_mut(h) {
            layer.plot_style = Handle::NONE;
        }
    }
    // A block being edited, the isolation and the layer states before are
    // this drawing's sessions', not the new file's.
    tables.block_edit = None;
    tables.isolation = None;
    tables.layer_history.clear();
    let mut out = Drafting::with_tables(tables, d.seed);
    if moved_to_origin {
        // A moved block reference's extent (and a tolerance's) is where
        // it is drawn now (mitcad#5322).
        for e in &mut entities {
            out.place(e);
        }
    }
    let mut header = (*d.header).clone();
    if moved_to_origin {
        header
            .others
            .retain(|v| !v.name.eq_ignore_ascii_case("$INSBASE"));
    }
    out.header = std::sync::Arc::new(header);
    out.model = Store::from_items(entities)
        .map_err(|_| "The entities hold one handle twice.".to_string())?;
    keep_used(&mut out);
    let written: HashSet<Handle> = out.model.handles().into_iter().collect();
    // What the entities name among each other: only what is written.
    let model_handles = out.model.handles();
    out.model.modify_many(&model_handles, |e| {
        only_written(e, &written);
    });
    rebase_xrefs(&mut out, paths);
    carry_objects(d, &mut out);
    Ok(out)
}

/// Writes a source as a DXF file of its own in a version chosen (None:
/// the drawing's own), with what the version's form left out.
pub fn write_wblock(
    d: &Drafting,
    source: &WblockSource,
    paths: &WblockPaths,
    version: Option<DxfVersion>,
) -> Result<(Vec<u8>, LeftOut), String> {
    let drawing = wblock_drawing(d, source, paths)?;
    let options = WriteOptions {
        version,
        ..WriteOptions::default()
    };
    let left = match version {
        Some(v) => in_version(&drawing, v.code()).1,
        // Its own version leaves out only regions (mitcad#6171).
        None => regions_left_out(&drawing, &written_version(&drawing, &options)),
    };
    Ok((write_bytes(&drawing, &options), left))
}

/// The entities a source writes, as the new model space has them, and
/// whether they were moved so that a base point is the origin.
fn source_entities(d: &Drafting, source: &WblockSource) -> Result<(Vec<Entity>, bool), String> {
    match source {
        WblockSource::Block(block) => {
            let Some(def) = d.tables.blocks.get(*block) else {
                return Err("the drawing has no such block".to_string());
            };
            if is_xref(def) {
                return Err(
                    "The block is an external reference: write the drawing it names.".to_string(),
                );
            }
            let entities = def.entities.iter().map(|e| (**e).clone()).collect();
            Ok((moved(entities, def.base), true))
        }
        WblockSource::Objects {
            space,
            handles,
            base,
        } => {
            if !base.iter().all(|v| v.is_finite()) {
                return Err("The base point is not a point.".to_string());
            }
            let store = d
                .space(space)
                .ok_or_else(|| "The drawing has no such space.".to_string())?;
            let wanted: BTreeSet<Handle> = handles.iter().copied().collect();
            if wanted.iter().any(|h| !store.contains(*h)) {
                return Err("An entity selected is not in this space.".to_string());
            }
            // In their draw order; a viewport is no object of a drawing of
            // its own.
            let entities: Vec<Entity> = store
                .iter()
                .filter(|e| wanted.contains(&e.handle))
                .filter(|e| !matches!(e.kind, EntityKind::Viewport(_)))
                .map(|e| (**e).clone())
                .collect();
            if entities.is_empty() {
                return Err("Select the objects to write.".to_string());
            }
            Ok((moved(entities, *base), true))
        }
        WblockSource::Entire => {
            let entities = d.model.iter().map(|e| (**e).clone()).collect();
            Ok((entities, false))
        }
    }
}

/// Entities moved so that `base` is the origin.
fn moved(mut entities: Vec<Entity>, base: P2) -> Vec<Entity> {
    if base != [0.0, 0.0] {
        let back = Similarity::translation([-base[0], -base[1]]);
        for e in &mut entities {
            e.transform(&back, false);
        }
    }
    entities
}

/// Leaves only what the model space's entities use (see the module).
fn keep_used(out: &mut Drafting) {
    // The blocks the entities show, nested ones too, and a scale
    // representation's block (a dimension's at that scale) of what is
    // shown: an external reference no entity shows goes (Purge keeps
    // them).
    let mut needs = Needs::default();
    for e in out.model.iter() {
        needs.entity(e);
    }
    let mut rep_blocks: BTreeSet<Handle> = BTreeSet::new();
    loop {
        needs.close(&out.tables);
        let shown: Vec<Handle> = needs.blocks.iter().copied().collect();
        let before = rep_blocks.len();
        let inner = shown
            .iter()
            .filter_map(|h| out.tables.blocks.get(*h))
            .flat_map(|b| b.entities.iter());
        for e in out.model.iter().chain(inner) {
            if let Some(a) = e.common.annotative.as_deref() {
                rep_blocks.extend(a.scales.iter().filter_map(|rep| rep.block));
            }
        }
        if rep_blocks.len() == before {
            break;
        }
        needs.blocks.extend(rep_blocks.iter().copied());
    }
    let unshown: Vec<Handle> = out
        .tables
        .blocks
        .iter()
        .filter(|b| is_xref(b) && !needs.blocks.contains(&b.handle))
        .map(|b| b.handle)
        .collect();
    let t = out.tables_mut();
    for h in unshown {
        t.blocks.remove(h);
    }
    // The groups keep the entities written; a group with none goes.
    let written: HashSet<Handle> = out.model.handles().into_iter().collect();
    let t = out.tables_mut();
    let groups: Vec<Handle> = t.groups.handles().collect();
    for h in groups {
        if let Some(g) = t.groups.get_mut(h) {
            g.entities.retain(|e| written.contains(e));
        }
    }
    // The current entries stay current when they stay; Purge keeps the
    // current ones, so they are the defaults while it runs.
    let current = (t.current_layer, t.current_text_style, t.current_dim_style);
    if let Some(l) = t.layers.by_name("0") {
        t.current_layer = l.handle;
    }
    if let Some(s) = t.text_styles.by_name("Standard") {
        t.current_text_style = s.handle;
    }
    if let Some(s) = t.dim_styles.by_name("Standard") {
        t.current_dim_style = s.handle;
    }
    purge(out, &PurgeOptions::default(), &rep_blocks);
    let t = out.tables_mut();
    if t.layers.contains(current.0) {
        t.current_layer = current.0;
    }
    if t.text_styles.contains(current.1) {
        t.current_text_style = current.1;
    }
    if t.dim_styles.contains(current.2) {
        t.current_dim_style = current.2;
    }
    // What the entities left and the blocks they show (those Purge left)
    // name besides the table entries: the images' and underlays'
    // definitions, which Purge keeps, and the representations' scales
    // (a block that went names none, mitcad#5322).
    let mut images: HashSet<Handle> = HashSet::new();
    let mut pdfs: HashSet<Handle> = HashSet::new();
    let mut factors: Vec<f64> = Vec::new();
    for e in out
        .model
        .iter()
        .chain(out.tables.blocks.iter().flat_map(|b| b.entities.iter()))
    {
        match &e.kind {
            EntityKind::Image(i) => {
                images.insert(i.definition);
            }
            EntityKind::PdfUnderlay(u) => {
                pdfs.insert(u.definition);
            }
            _ => {}
        }
        if let Some(a) = e.common.annotative.as_deref() {
            factors.extend(a.scales.iter().map(|rep| rep.scale.factor()));
        }
    }
    let t = out.tables_mut();
    let unused: Vec<Handle> = t
        .image_defs
        .handles()
        .filter(|h| !images.contains(h))
        .collect();
    for h in unused {
        t.image_defs.remove(h);
    }
    let unused: Vec<Handle> = t.pdf_defs.handles().filter(|h| !pdfs.contains(h)).collect();
    for h in unused {
        t.pdf_defs.remove(h);
    }
    // The annotation scales the representations and `$CANNOSCALE` name;
    // the standard list (none kept) stays as it is.
    let current_scale = out.header.cannoscale.to_lowercase();
    let t = out.tables_mut();
    if !t.scales.is_empty() {
        t.scales.retain(|s| {
            s.scale.name.to_lowercase() == current_scale
                || factors
                    .iter()
                    .any(|f| (f - s.scale.factor()).abs() <= 1e-9 * f.abs().max(1.0))
        });
    }
}

/// What an entity names among the entities, left with those written: a
/// dimension's ties, a hatch's boundary sources, a leader's annotation;
/// its context data is made again by the writer.
fn only_written(e: &mut Entity, written: &HashSet<Handle>) {
    crate::dimension::follow::relink(&mut e.kind, |h| written.contains(&h).then_some(h));
    match &mut e.kind {
        EntityKind::Hatch(hatch) => {
            for l in &mut hatch.loops {
                l.sources.retain(|h| written.contains(h));
            }
            if hatch.loops.iter().all(|l| l.sources.is_empty()) {
                hatch.associative = false;
            }
        }
        EntityKind::Leader(leader) => {
            leader.annotation = leader.annotation.filter(|h| written.contains(h));
        }
        _ => {}
    }
    without_context_data(e);
}

/// An annotative entity's representations without their context data
/// objects: the writer makes them for the new file.
fn without_context_data(e: &mut Entity) {
    if let Some(a) = e.common.annotative.as_deref_mut() {
        for rep in &mut a.scales {
            rep.context = Handle::NONE;
            rep.moved = None;
        }
    }
}

/// External references' paths against the new file's folder.
fn rebase_xrefs(out: &mut Drafting, paths: &WblockPaths) {
    let Some(folder) = paths.folder.as_deref() else {
        return;
    };
    let folder = lexical(folder);
    let t = out.tables_mut();
    let xrefs: Vec<Handle> = t
        .blocks
        .iter()
        .filter(|b| is_xref(b))
        .map(|b| b.handle)
        .collect();
    for h in xrefs {
        if let Some(b) = t.blocks.get_mut(h) {
            let file = resolved(b.xref_path.trim(), paths.design.as_deref());
            if file.is_absolute() {
                b.xref_path = stored_path(&lexical(&file), Some(&folder));
            }
        }
    }
}

/// A path with `.` parts left out and each `..` taking the part before it
/// away.
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !matches!(out.components().next_back(), Some(Component::Normal(_))) || !out.pop()
                {
                    out.push(c);
                }
            }
            other => out.push(other),
        }
    }
    out
}

/// Carries the objects owned by what the new drawing holds (see the
/// module), their reactors left with what is there.
fn carry_objects(d: &Drafting, out: &mut Drafting) {
    let mut owned: HashMap<Handle, Vec<&RawObject>> = HashMap::new();
    for o in d.objects.iter() {
        if let Some(owner) = owner_of(&o.groups) {
            owned.entry(owner).or_default().push(o);
        }
    }
    let mut present: HashSet<Handle> = out.handles().into_iter().collect();
    let mut queue: Vec<Handle> = present.iter().copied().collect();
    let mut carried: Vec<RawObject> = Vec::new();
    let mut left_behind: HashSet<Handle> = HashSet::new();
    let mut emptied: HashSet<Handle> = HashSet::new();
    while let Some(owner) = queue.pop() {
        let Some(below) = owned.get(&owner) else {
            continue;
        };
        for o in below {
            if left_behind.contains(&o.handle) || !present.insert(o.handle) {
                continue;
            }
            let mut o = (*o).clone();
            // The context data the writer makes again.
            let managers: Vec<Handle> = dict_entries(&o.groups)
                .into_iter()
                .filter(|(n, _)| n.eq_ignore_ascii_case(CONTEXT_MANAGER))
                .map(|(_, h)| h)
                .collect();
            if !managers.is_empty() {
                left_behind.extend(managers.iter().copied());
                o.groups = without_entry(&o.groups, CONTEXT_MANAGER);
                if dict_entries(&o.groups).is_empty() {
                    emptied.insert(o.handle);
                    present.remove(&o.handle);
                    continue;
                }
            }
            queue.push(o.handle);
            carried.push(o);
        }
    }
    // An extension dictionary left empty is not written.
    if !emptied.is_empty() {
        let handles = out.model.handles();
        out.model.modify_many(&handles, |e| {
            if emptied.contains(&e.common.attached.xdictionary) {
                e.common.attached.xdictionary = Handle::NONE;
            }
        });
        let t = out.tables_mut();
        let blocks: Vec<Handle> = t.blocks.handles().collect();
        for b in blocks {
            if let Some(def) = t.blocks.get_mut(b) {
                let inner = def.entities.handles();
                def.entities.modify_many(&inner, |e| {
                    if emptied.contains(&e.common.attached.xdictionary) {
                        e.common.attached.xdictionary = Handle::NONE;
                    }
                    without_context_data(e);
                });
            }
        }
    } else {
        let t = out.tables_mut();
        let blocks: Vec<Handle> = t.blocks.handles().collect();
        for b in blocks {
            if let Some(def) = t.blocks.get_mut(b) {
                let inner = def.entities.handles();
                def.entities.modify_many(&inner, without_context_data);
            }
        }
    }
    for o in &mut carried {
        o.groups = reactors_present(&o.groups, &present);
    }
    let handles = out.model.handles();
    out.model.modify_many(&handles, |e| {
        e.common.attached.reactors.retain(|r| present.contains(r));
    });
    // The table entries' reactors (a group's, an image definition's
    // dictionary of this drawing) too: the writer makes the new file's
    // dictionaries (mitcad#5322).
    let t = out.tables_mut();
    reactors_kept(&mut t.layers, &present, |e| &mut e.attached);
    reactors_kept(&mut t.linetypes, &present, |e| &mut e.attached);
    reactors_kept(&mut t.text_styles, &present, |e| &mut e.attached);
    reactors_kept(&mut t.dim_styles, &present, |e| &mut e.attached);
    reactors_kept(&mut t.blocks, &present, |e| &mut e.attached);
    reactors_kept(&mut t.mline_styles, &present, |e| &mut e.attached);
    reactors_kept(&mut t.mleader_styles, &present, |e| &mut e.attached);
    reactors_kept(&mut t.table_styles, &present, |e| &mut e.attached);
    reactors_kept(&mut t.groups, &present, |e| &mut e.attached);
    reactors_kept(&mut t.image_defs, &present, |e| &mut e.attached);
    reactors_kept(&mut t.pdf_defs, &present, |e| &mut e.attached);
    reactors_kept(&mut t.ucss, &present, |e| &mut e.attached);
    // In the file's order.
    let order: HashMap<Handle, usize> = d
        .objects
        .iter()
        .enumerate()
        .map(|(i, o)| (o.handle, i))
        .collect();
    carried.sort_by_key(|o| order.get(&o.handle).copied().unwrap_or(usize::MAX));
    if let Ok(objects) = Store::from_items(carried) {
        out.objects = objects;
    }
}

/// A table's entries with their reactors left with those `present`.
fn reactors_kept<T: TableEntry>(
    table: &mut Table<T>,
    present: &HashSet<Handle>,
    attached: impl Fn(&mut T) -> &mut Attached,
) {
    let handles: Vec<Handle> = table.handles().collect();
    for h in handles {
        if let Some(e) = table.get_mut(h) {
            attached(e).reactors.retain(|r| present.contains(r));
        }
    }
}

/// A dictionary's groups without the entry `name` (its DXF 3 and the 350
/// or 360 after it).
fn without_entry(groups: &[RawGroup], name: &str) -> Vec<RawGroup> {
    let mut out = Vec::with_capacity(groups.len());
    let mut skip_next = false;
    for g in groups {
        if skip_next && matches!(g.0, 350 | 360) {
            skip_next = false;
            continue;
        }
        if g.0 == 3 && g.1.eq_ignore_ascii_case(name) {
            skip_next = true;
            continue;
        }
        out.push(g.clone());
    }
    out
}

/// An object's groups with its reactors (DXF 330 inside
/// `{ACAD_REACTORS`) left with those `present`; the braces go when none
/// is left.
fn reactors_present(groups: &[RawGroup], present: &HashSet<Handle>) -> Vec<RawGroup> {
    let mut out: Vec<RawGroup> = Vec::with_capacity(groups.len());
    let mut i = 0;
    while i < groups.len() {
        let g = &groups[i];
        if g.0 == 102 && g.1.trim().eq_ignore_ascii_case("{ACAD_REACTORS") {
            let mut kept: Vec<RawGroup> = Vec::new();
            let mut j = i + 1;
            while j < groups.len() && !(groups[j].0 == 102 && groups[j].1.trim() == "}") {
                let r = &groups[j];
                let gone = r.0 == 330
                    && Handle::parse_hex(&r.1)
                        .is_some_and(|h| !h.is_none() && !present.contains(&h));
                if !gone {
                    kept.push(r.clone());
                }
                j += 1;
            }
            if !kept.is_empty() {
                out.push(g.clone());
                out.extend(kept);
                if j < groups.len() {
                    out.push(groups[j].clone());
                }
            }
            i = j + 1;
            continue;
        }
        out.push(g.clone());
        i += 1;
    }
    out
}
