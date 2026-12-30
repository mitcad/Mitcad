// SPDX-License-Identifier: MIT
//! External references (mitcad#4755): another drawing's model space shown
//! in this one as a block whose content is loaded from that drawing's file
//! (DXF's block with flag 4 and its path in group 1).
//!
//! - [`attach`] makes the block of a drawing read from its file (the
//!   caller reads it: DXF or DWG, [`read_reference`]) and loads its
//!   content. The block's name is the reference's name; the attached
//!   drawing's layers, line types, text, dimension, multiline,
//!   multileader and table styles, image definitions and named blocks come
//!   along named `<reference>|<name>` (dependent entries, as files name
//!   them), but layer `0`, `Defpoints` and the line types `ByLayer`,
//!   `ByBlock` and `Continuous`, which are this drawing's. Its lengths are
//!   scaled from its unit to this drawing's when both have one. The
//!   block's base point is the drawing's (`$INSBASE`, mitcad#5192), so
//!   that a reference places that point at its insertion point.
//! - Nested references (mitcad#5192): the attached drawing's own
//!   attachments are loaded with it ([`read_reference`], [`nest`]), each
//!   from its file against the folder of the drawing naming it; its
//!   overlays are not, as the format defines. A nested reference is a
//!   block of this drawing under its own name, its entries named
//!   `<nested>|<name>`, its path made relative to this drawing's folder
//!   where it was relative ([`rebased`]); a drawing that refers back to
//!   one holding it is refused in words. Detaching or reloading a
//!   reference takes out the nested ones nothing else holds.
//! - [`load_opened`]: a drawing read from a DXF or DWG file has its
//!   references' blocks and dependent entries without their entities;
//!   each is loaded from its file (a relative path against the opened
//!   file's folder), and [`Loading`] counts those not found, in words.
//! - [`reload`] takes the content out (and its dependent entries nothing
//!   else uses) and loads the drawing again.
//! - [`detach`] takes the content and the block out, with every reference
//!   of it in the spaces and the blocks.
//! - [`bind`] makes it a block of this drawing: [`BindMode::Bind`] keeps
//!   its dependent entries apart, renamed `<reference>$<n>$<name>` (the
//!   smallest `n` from 0 that no entry has); [`BindMode::Insert`] loads it
//!   again under the entries' own names, this drawing's entry of a name
//!   used where it has one. Either way it no longer names a file.
//!
//! The path stored is relative to the design's folder where the file is
//! on the same drive ([`stored_path`]), so that a project moves whole;
//! [`resolved`] finds the file again. An overlay ([`BlockDef::overlay`])
//! is attached and kept as an attachment is; the flag goes to and comes
//! from DXF.
//!
//! The content is loaded through the drafting clipboard (mitcad#4750):
//! copied from the drawing's model space, its entries named as above,
//! pasted with new handles, then made the block's entities. A file
//! written of this drawing holds no external reference's entities (a file
//! loads them from the reference's own file). Attaching, reloading,
//! detaching and binding look at every entity of the drawing once, as a
//! changed block's references are updated ([`Drafting::block_changed`]).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use mitcad_geom2d::geometry::P2;
use serde::{Deserialize, Serialize};

use crate::blocks::check_block_name;
use crate::blocks::import::SourceDrawing;
use crate::clipboard::{self, Clip, Needs};
use crate::entity::{Entity, EntityKind};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};
use crate::store::Store;
use crate::tables::{BlockDef, Table, TableEntry};

/// What separates a reference's name from an entry's in a dependent
/// entry's name.
pub const SEPARATOR: char = '|';

/// How [`bind`] makes an external reference a block of the drawing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BindMode {
    /// Its entries kept apart as `<reference>$<n>$<name>`.
    #[default]
    Bind,
    /// Its entries merged into the drawing's by name.
    Insert,
}

/// What loading a reference's content did.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Loaded {
    /// The reference's block.
    pub block: Handle,
    /// How many entities it holds.
    pub entities: usize,
    /// How many of the drawing's entities could not be taken (regions'
    /// bodies, viewports, entities MitCad does not read).
    pub left_out: usize,
}

/// Whether a block is an external reference.
pub fn is_xref(block: &BlockDef) -> bool {
    !block.xref_path.is_empty()
}

/// Whether a layer stays the drawing's own when a reference brings one of
/// its name.
fn own_layer(name: &str) -> bool {
    name == "0" || name.eq_ignore_ascii_case("Defpoints")
}

/// Whether a line type stays the drawing's own.
fn own_linetype(name: &str) -> bool {
    ["ByLayer", "ByBlock", "Continuous"]
        .iter()
        .any(|n| name.eq_ignore_ascii_case(n))
}

/// The name of an entry a reference brings: `<reference>|<name>`.
pub fn dependent_name(reference: &str, name: &str) -> String {
    format!("{reference}{SEPARATOR}{name}")
}

/// Whether an entry's name is one a reference of this name brought.
pub fn depends_on(name: &str, reference: &str) -> bool {
    name.as_bytes().get(reference.len()) == Some(&(SEPARATOR as u8))
        && name
            .get(..reference.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(reference))
}

/// What a clip's named entry is, for naming it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    Layer,
    Linetype,
    Other,
}

/// Each name of a clip's table entries: its layers, line types, text,
/// dimension, multiline, multileader and table styles, image definitions
/// and named blocks but external references'.
fn each_name(clip: &mut Clip, mut f: impl FnMut(Entry, &mut String)) {
    for l in &mut clip.layers {
        f(Entry::Layer, &mut l.name);
    }
    for l in &mut clip.linetypes {
        f(Entry::Linetype, &mut l.name);
    }
    for s in &mut clip.text_styles {
        f(Entry::Other, &mut s.name);
    }
    for s in &mut clip.dim_styles {
        f(Entry::Other, &mut s.name);
    }
    for s in &mut clip.mline_styles {
        f(Entry::Other, &mut s.name);
    }
    for s in &mut clip.mleader_styles {
        f(Entry::Other, &mut s.name);
    }
    for s in &mut clip.table_styles {
        f(Entry::Other, &mut s.name);
    }
    for i in &mut clip.image_defs {
        f(Entry::Other, &mut i.name);
    }
    for b in &mut clip.blocks {
        if !b.block.anonymous && !is_xref(&b.block) {
            f(Entry::Other, &mut b.block.name);
        }
    }
}

/// Names a clip's entries as a reference's; those a nested reference
/// brought (`<nested>|<name>`) keep their names.
fn name_entries(clip: &mut Clip, reference: &str) {
    each_name(clip, |entry, name| {
        let own = match entry {
            Entry::Layer => own_layer(name),
            Entry::Linetype => own_linetype(name),
            Entry::Other => false,
        };
        if !own && !name.contains(SEPARATOR) {
            *name = dependent_name(reference, name);
        }
    });
}

/// Renames the entries of a clip a nested reference `old` brought as
/// `new`'s.
fn rename_dependents(clip: &mut Clip, old: &str, new: &str) {
    each_name(clip, |_, name| {
        if depends_on(name, old) {
            *name = format!("{new}{}", &name[old.len()..]);
        }
    });
}

/// The nested references' blocks of a clip loaded into `block` of `d`,
/// as `d` holds them: their paths against the folder of `parent` (the
/// path `d` stores for the reference, [`rebased`]); one whose name a block
/// of `d` that is no external reference has (or `block` itself) renamed
/// with ` (2)`, ` (3)`, … after it, with the entries named as its.
fn place_nested(clip: &mut Clip, d: &Drafting, block: Handle, parent: &str) {
    let mut taken: BTreeSet<String> = d
        .tables
        .blocks
        .iter()
        .map(|b| b.name.to_lowercase())
        .collect();
    taken.extend(clip.blocks.iter().map(|b| b.block.name.to_lowercase()));
    let mut renames: Vec<(String, String)> = Vec::new();
    for cb in &mut clip.blocks {
        if !is_xref(&cb.block) {
            continue;
        }
        cb.block.xref_path = rebased(parent, &cb.block.xref_path);
        let clash = d
            .tables
            .blocks
            .by_name(&cb.block.name)
            .is_some_and(|b| !is_xref(b) || b.handle == block);
        if clash {
            let free = (2..)
                .map(|n| format!("{} ({n})", cb.block.name))
                .find(|n| !taken.contains(&n.to_lowercase()))
                .expect("the numbers go on");
            taken.insert(free.to_lowercase());
            renames.push((cb.block.name.clone(), free.clone()));
            cb.block.name = free;
        }
    }
    for (old, new) in renames {
        rename_dependents(clip, &old, &new);
    }
}

/// A drawing's base point (`$INSBASE`): the point of it a reference
/// places at its insertion point; the origin when the header has none.
pub fn base_point(d: &Drafting) -> P2 {
    let Some(var) = d.header.other("$INSBASE") else {
        return [0.0, 0.0];
    };
    let at = |code: i32| {
        var.groups
            .iter()
            .find(|g| g.0 == code)
            .and_then(|g| g.1.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
    };
    [at(10), at(20)]
}

/// The block of an external reference, refused in words for another.
fn xref_block(d: &Drafting, block: Handle) -> Result<&BlockDef, String> {
    let def = d
        .tables
        .blocks
        .get(block)
        .ok_or_else(|| "The drawing has no such block.".to_string())?;
    if !is_xref(def) {
        return Err("The block is not an external reference.".to_string());
    }
    Ok(def)
}

fn not_editing(d: &Drafting) -> Result<(), String> {
    match d.block_edit() {
        Some(edit) if edit.xref.is_some() => Err(edit::CLOSE_FIRST.to_string()),
        Some(_) => Err("Close the block edited in place first.".to_string()),
        None => Ok(()),
    }
}

/// Loads a drawing's model space into a block: its entries named as a
/// reference's when `reference` is given, its lengths scaled from its unit
/// to this drawing's, the block's base point the drawing's (`$INSBASE`),
/// its nested references placed ([`place_nested`]). A block of this
/// drawing of a name the drawing's has, and no entities, takes the
/// drawing's (a drawing read from a file names its references' blocks
/// without their entities).
fn load(
    d: &mut Drafting,
    block: Handle,
    source: &Drafting,
    reference: Option<&str>,
) -> Result<Loaded, String> {
    let parent = d
        .tables
        .blocks
        .get(block)
        .map(|b| b.xref_path.clone())
        .unwrap_or_default();
    // From its unit to this drawing's; unitless on either side, unscaled.
    let factor = match (source.units().mm_per_unit(), d.units().mm_per_unit()) {
        (Some(from), Some(to)) if from > 0.0 && to > 0.0 => Some(from / to),
        _ => None,
    };
    let scale = factor.unwrap_or(1.0);
    let insbase = base_point(source);
    let base = [insbase[0] * scale, insbase[1] * scale];
    let handles = source.model.handles();
    let mut clip = match clipboard::copy(source, &SpaceId::Model, &handles, [0.0, 0.0]) {
        Ok(clip) => clip,
        // Nothing it could take: an empty block.
        Err(_) => {
            if let Some(def) = d.tables_mut().blocks.get_mut(block) {
                def.base = base;
            }
            d.block_changed(block);
            return Ok(Loaded {
                block,
                entities: 0,
                left_out: handles.len(),
            });
        }
    };
    if let Some(name) = reference {
        name_entries(&mut clip, name);
    }
    place_nested(&mut clip, d, block, &parent);
    // Pasted into a paper space of its own (paper millimetres), so the
    // clip's millimetres per unit is the factor from its unit to this
    // drawing's.
    clip.mm_per_unit = factor;
    let key = (0..)
        .map(|n| format!("*XREF{n}"))
        .find(|k| !d.papers.contains_key(k))
        .expect("the numbers go on");
    d.papers.insert(key.clone(), Store::new());
    let pasted = clipboard::paste_with(d, &SpaceId::Paper(key.clone()), &clip, [0.0, 0.0], true);
    let store = d.papers.remove(&key).unwrap_or_default();
    let pasted = pasted?;
    if let Some(def) = d.tables_mut().blocks.get_mut(block) {
        def.entities = store;
        def.base = base;
    }
    d.block_changed(block);
    Ok(Loaded {
        block,
        entities: pasted.len(),
        left_out: clip.left_out,
    })
}

/// Entries of a table to take out: in `ours`, not in `others`, matching
/// `taken`, never `keep`.
fn unused<T: TableEntry>(
    table: &Table<T>,
    ours: &BTreeSet<Handle>,
    others: &BTreeSet<Handle>,
    keep: Handle,
    taken: impl Fn(&T) -> bool,
) -> Vec<Handle> {
    ours.iter()
        .filter(|h| !others.contains(*h) && **h != keep)
        .filter(|h| table.get(**h).is_some_and(&taken))
        .copied()
        .collect()
}

/// Takes a reference's content out of its block, and the entries it
/// brought that nothing else uses: those named as its (`<reference>|…`),
/// anonymous blocks, and the nested references it holds with the entries
/// named as theirs.
fn unload(d: &mut Drafting, block: Handle, reference: &str) {
    let content = match d.tables_mut().blocks.get_mut(block) {
        Some(def) => std::mem::take(&mut def.entities),
        None => return,
    };
    let tables = &d.tables;
    let mut ours = Needs::default();
    for e in content.iter() {
        ours.entity(e);
    }
    ours.close(tables);
    let mut others = Needs::default();
    for e in d.model.iter() {
        others.entity(e);
    }
    for paper in d.papers.values() {
        for e in paper.iter() {
            others.entity(e);
        }
    }
    for b in tables
        .blocks
        .iter()
        .filter(|b| !ours.blocks.contains(&b.handle))
    {
        for e in b.entities.iter() {
            others.entity(e);
        }
    }
    others.close(tables);
    // The nested references only its content holds go with it.
    let nested = unused(&tables.blocks, &ours.blocks, &others.blocks, block, is_xref);
    let mut references = vec![reference.to_string()];
    references.extend(
        nested
            .iter()
            .filter_map(|h| tables.blocks.get(*h))
            .map(|b| b.name.clone()),
    );
    let named = |name: &str| references.iter().any(|r| depends_on(name, r));
    let layers = unused(
        &tables.layers,
        &ours.layers,
        &others.layers,
        tables.current_layer,
        |l| named(&l.name),
    );
    let linetypes = unused(
        &tables.linetypes,
        &ours.linetypes,
        &others.linetypes,
        Handle::NONE,
        |l| named(&l.name),
    );
    let text_styles = unused(
        &tables.text_styles,
        &ours.text_styles,
        &others.text_styles,
        tables.current_text_style,
        |s| named(&s.name),
    );
    let dim_styles = unused(
        &tables.dim_styles,
        &ours.dim_styles,
        &others.dim_styles,
        tables.current_dim_style,
        |s| named(&s.name),
    );
    let mline_styles = unused(
        &tables.mline_styles,
        &ours.mline_styles,
        &others.mline_styles,
        Handle::NONE,
        |s| named(&s.name),
    );
    let mleader_styles = unused(
        &tables.mleader_styles,
        &ours.mleader_styles,
        &others.mleader_styles,
        Handle::NONE,
        |s| named(&s.name),
    );
    let table_styles = unused(
        &tables.table_styles,
        &ours.table_styles,
        &others.table_styles,
        Handle::NONE,
        |s| named(&s.name),
    );
    let image_defs = unused(
        &tables.image_defs,
        &ours.image_defs,
        &others.image_defs,
        Handle::NONE,
        |i| named(&i.name),
    );
    let blocks = unused(&tables.blocks, &ours.blocks, &others.blocks, block, |b| {
        b.anonymous || named(&b.name) || is_xref(b)
    });
    let tables = d.tables_mut();
    for h in layers {
        tables.layers.remove(h);
    }
    for h in linetypes {
        tables.linetypes.remove(h);
    }
    for h in text_styles {
        tables.text_styles.remove(h);
    }
    for h in dim_styles {
        tables.dim_styles.remove(h);
    }
    for h in mline_styles {
        tables.mline_styles.remove(h);
    }
    for h in mleader_styles {
        tables.mleader_styles.remove(h);
    }
    for h in table_styles {
        tables.table_styles.remove(h);
    }
    for h in image_defs {
        tables.image_defs.remove(h);
    }
    for h in blocks {
        tables.blocks.remove(h);
    }
}

/// Attaches a drawing read from its file as an external reference named
/// `name`, its path `path` as stored ([`stored_path`]); an overlay when
/// `overlay`. Refused in words for a name a block has or cannot have, an
/// empty path, or while a block is edited in place. The reference is not
/// placed: [`Drafting::insert_block`] does that.
pub fn attach(
    d: &mut Drafting,
    name: &str,
    path: &str,
    source: &Drafting,
    overlay: bool,
) -> Result<Loaded, String> {
    not_editing(d)?;
    check_block_name(&d.tables, name, None)?;
    if path.trim().is_empty() {
        return Err("An external reference needs its drawing's file.".to_string());
    }
    let handle = d.next_handle();
    let mut def = BlockDef::new(handle, name, [0.0, 0.0]);
    def.xref_path = path.trim().to_string();
    def.overlay = overlay;
    d.tables_mut().blocks.insert(def);
    match load(d, handle, source, Some(name)) {
        Ok(loaded) => Ok(loaded),
        Err(why) => {
            d.tables_mut().blocks.remove(handle);
            Err(why)
        }
    }
}

/// Loads an external reference's drawing again, read from its file.
pub fn reload(d: &mut Drafting, block: Handle, source: &Drafting) -> Result<Loaded, String> {
    not_editing(d)?;
    let name = xref_block(d, block)?.name.clone();
    unload(d, block, &name);
    load(d, block, source, Some(&name))
}

/// Whether an entity is a reference of a block.
fn refers_to(e: &Entity, block: Handle) -> bool {
    matches!(&e.kind, EntityKind::Insert(i) if i.block == block)
}

/// Takes the references of a block out of a store; how many.
fn take_references(store: &mut Store<Entity>, block: Handle) -> usize {
    let handles: Vec<Handle> = store
        .iter()
        .filter(|e| refers_to(e, block))
        .map(|e| e.handle)
        .collect();
    if handles.is_empty() {
        return 0;
    }
    store.remove_many(&handles).len()
}

/// Detaches an external reference: its content, the entries it brought
/// that nothing else uses, its block and every reference of it go.
/// Returns how many references went.
pub fn detach(d: &mut Drafting, block: Handle) -> Result<usize, String> {
    not_editing(d)?;
    let name = xref_block(d, block)?.name.clone();
    unload(d, block, &name);
    let mut gone = take_references(&mut d.model, block);
    for paper in d.papers.values_mut() {
        gone += take_references(paper, block);
    }
    let mut holding = Vec::new();
    let tables = d.tables_mut();
    tables.blocks.remove(block);
    let others: Vec<Handle> = tables.blocks.handles().collect();
    for h in others {
        if let Some(def) = tables.blocks.get_mut(h) {
            let n = take_references(&mut def.entities, block);
            if n > 0 {
                gone += n;
                holding.push(h);
            }
        }
    }
    for h in holding {
        d.block_changed(h);
    }
    Ok(gone)
}

/// The smallest `n` from 0 for which `<reference>$<n>$<name>` is no
/// entry's name of a table.
fn bound_name<T: TableEntry>(table: &Table<T>, reference: &str, name: &str) -> String {
    (0..)
        .map(|n| format!("{reference}${n}${name}"))
        .find(|candidate| table.by_name(candidate).is_none())
        .expect("the numbers go on")
}

/// Renames a table's entries brought by a reference as bound ones.
fn bind_names<T: TableEntry>(
    table: &mut Table<T>,
    reference: &str,
    rename: impl Fn(&mut T, String),
) {
    let handles: Vec<Handle> = table
        .iter()
        .filter(|e| depends_on(e.name(), reference))
        .map(|e| e.handle())
        .collect();
    for h in handles {
        let Some(own) = table
            .get(h)
            .map(|e| e.name()[reference.len() + 1..].to_string())
        else {
            continue;
        };
        let name = bound_name(table, reference, &own);
        if let Some(e) = table.get_mut(h) {
            rename(e, name);
        }
    }
}

/// Binds an external reference: its block becomes a block of the drawing
/// that names no file. [`BindMode::Bind`] renames the entries it brought
/// (`<reference>$<n>$<name>`); [`BindMode::Insert`] loads `source` (its
/// drawing read from its file again) under the entries' own names, the
/// drawing's entry of a name used where it has one, the entries it
/// brought taken out where nothing else uses them.
pub fn bind(
    d: &mut Drafting,
    block: Handle,
    mode: BindMode,
    source: Option<&Drafting>,
) -> Result<Loaded, String> {
    not_editing(d)?;
    let name = xref_block(d, block)?.name.clone();
    let loaded = match mode {
        BindMode::Bind => {
            let tables = d.tables_mut();
            bind_names(&mut tables.layers, &name, |e, n| e.name = n);
            bind_names(&mut tables.linetypes, &name, |e, n| e.name = n);
            bind_names(&mut tables.text_styles, &name, |e, n| e.name = n);
            bind_names(&mut tables.dim_styles, &name, |e, n| e.name = n);
            bind_names(&mut tables.mline_styles, &name, |e, n| e.name = n);
            bind_names(&mut tables.mleader_styles, &name, |e, n| e.name = n);
            bind_names(&mut tables.table_styles, &name, |e, n| e.name = n);
            bind_names(&mut tables.image_defs, &name, |e, n| e.name = n);
            bind_names(&mut tables.blocks, &name, |e, n| e.name = n);
            let entities = tables.blocks.get(block).map_or(0, |b| b.entities.len());
            Loaded {
                block,
                entities,
                left_out: 0,
            }
        }
        BindMode::Insert => {
            let Some(source) = source else {
                return Err("Binding by insert reads the reference's drawing again.".to_string());
            };
            unload(d, block, &name);
            load(d, block, source, None)?
        }
    };
    if let Some(def) = d.tables_mut().blocks.get_mut(block) {
        def.xref_path.clear();
        def.xref_stamp.clear();
        def.overlay = false;
    }
    Ok(loaded)
}

// --- Paths --------------------------------------------------------------------

fn same(a: &Component<'_>, b: &Component<'_>) -> bool {
    if cfg!(windows) {
        a.as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case(&b.as_os_str().to_string_lossy())
    } else {
        a == b
    }
}

/// A path written with `/` between its parts.
fn slashed(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// The path an external reference stores for its file: relative to the
/// design's folder `base` (with `..` up from it) when both are absolute
/// and on the same drive or root, else the file's path as given; `/`
/// between the parts either way.
pub fn stored_path(file: &Path, base: Option<&Path>) -> String {
    let Some(base) = base else {
        return slashed(file);
    };
    let plain = |p: &Path| {
        p.is_absolute()
            && p.components()
                .all(|c| !matches!(c, Component::CurDir | Component::ParentDir))
    };
    if !plain(file) || !plain(base) {
        return slashed(file);
    }
    let f: Vec<Component<'_>> = file.components().collect();
    let b: Vec<Component<'_>> = base.components().collect();
    let roots = f
        .iter()
        .take_while(|c| !matches!(c, Component::Normal(_)))
        .count();
    let common = f.iter().zip(&b).take_while(|(x, y)| same(x, y)).count();
    if common < roots || common == 0 || common == f.len() {
        return slashed(file);
    }
    let mut parts: Vec<String> = vec!["..".to_string(); b.len() - common];
    parts.extend(
        f[common..]
            .iter()
            .map(|c| c.as_os_str().to_string_lossy().into_owned()),
    );
    parts.join("/")
}

/// The file a stored path names: a relative one against the design's
/// folder `base` when there is one.
pub fn resolved(stored: &str, base: Option<&Path>) -> PathBuf {
    let path = Path::new(stored);
    match base {
        Some(base) if path.is_relative() => base.join(path),
        _ => path.to_path_buf(),
    }
}

/// A path with `.` parts left out and each `..` taking the part before it
/// away where there is one; `/` between the parts.
fn normalized(path: &Path) -> String {
    let mut parts: Vec<Component<'_>> = Vec::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir if matches!(parts.last(), Some(Component::Normal(_))) => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    slashed(&parts.iter().collect::<PathBuf>())
}

/// A nested reference's path as the drawing holding its parent stores it
/// (mitcad#5192): a relative `path` (as the parent's drawing names it,
/// against that drawing's folder) against the folder of `parent`, the
/// parent's stored path; an absolute one, or one from a root, as it is.
pub fn rebased(parent: &str, path: &str) -> String {
    let path = path.trim();
    let p = Path::new(path);
    if path.is_empty() || p.is_absolute() || p.has_root() {
        return path.to_string();
    }
    let folder = Path::new(parent.trim()).parent().unwrap_or(Path::new(""));
    normalized(&folder.join(p))
}

/// A free name for a reference to a file: its name without its extension,
/// or with ` (2)`, ` (3)`, … after it when a block has that name. None
/// when the file's name cannot be a block's.
pub fn free_name(d: &Drafting, file: &Path) -> Option<String> {
    let stem = file.file_stem()?.to_string_lossy().trim().to_string();
    check_block_name(&d.tables, &stem, None)
        .ok()
        .map(|_| stem.clone())
        .or_else(|| {
            (2..1000)
                .map(|n| format!("{stem} ({n})"))
                .find(|n| check_block_name(&d.tables, n, None).is_ok())
        })
}

// --- Files --------------------------------------------------------------------

/// Where a command line reads external references' files (mitcad#4755):
/// given only where its host lets it read files (the app, never an
/// external client); `folder` is the design's, against which relative
/// paths are read and stored.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct XrefFiles {
    pub folder: Option<PathBuf>,
    /// Drawing files open in the app's tabs with changes not saved
    /// (mitcad#5215): Edit Reference refuses a reference of one.
    pub unsaved: Vec<PathBuf>,
    /// What reads a MitCad design file's drawings (mitcad#5810: Insert's
    /// blocks of a design), given by the model; None where designs are
    /// not read.
    pub designs: Option<DesignReader>,
}

/// Reads a MitCad design file's drawings with their 2D drafting, read
/// only (mitcad#5810): the model's reader, given to the command line
/// through [`XrefFiles::designs`], as the drafting crate reads no design
/// file. Refused in words for a file that is not a design.
#[derive(Clone)]
pub struct DesignReader(pub Arc<ReadDesign>);

/// The function a [`DesignReader`] holds.
pub type ReadDesign = dyn Fn(&Path) -> Result<Vec<SourceDrawing>, String> + Send + Sync;

impl DesignReader {
    /// A design's drawings.
    pub fn read(&self, file: &Path) -> Result<Vec<SourceDrawing>, String> {
        (self.0)(file)
    }
}

impl std::fmt::Debug for DesignReader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DesignReader")
    }
}

/// The same reader when it is the same function held.
impl PartialEq for DesignReader {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for DesignReader {}

impl XrefFiles {
    /// The file a path typed or stored names.
    pub fn file(&self, path: &str) -> PathBuf {
        let file = resolved(path.trim(), self.folder.as_deref());
        std::path::absolute(&file).unwrap_or(file)
    }

    /// The path stored for a file.
    pub fn stored(&self, file: &Path) -> String {
        stored_path(file, self.folder.as_deref())
    }
}

/// Whether a file is a drawing an external reference can name: a `.dxf`
/// or `.dwg` file that is there.
pub fn is_drawing_file(file: &Path) -> bool {
    file.is_file()
        && file
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("dxf") || e.eq_ignore_ascii_case("dwg"))
}

/// A drawing file read for an external reference, `.dwg` by its
/// extension, else DXF: its drafting and the reader's notes.
pub fn read_drawing(file: &Path) -> Result<(Drafting, Vec<String>), String> {
    let dwg = file
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("dwg"));
    if dwg {
        let read = crate::dwg::read_file(file)?;
        let notes = read.notes();
        Ok((read.dxf.drafting, notes))
    } else {
        let read = crate::dxf::read_file(file)?;
        Ok((read.drafting, read.warnings))
    }
}

// --- Nested references and opened files ------------------------------------------

/// Reads a drawing file an external reference names (a test gives its
/// own).
pub type ReadDrawing<'a> = dyn FnMut(&Path) -> Result<Drafting, String> + 'a;

/// Why references that refer back to a drawing holding them are refused.
const LOOP: &str =
    "The external references make a loop: a drawing refers back to a drawing that holds it.";

/// What loading a drawing's external references from their files did
/// (mitcad#5192).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Loading {
    /// References loaded, nested ones among them.
    pub loaded: usize,
    /// References whose files were not found or could not be read: they
    /// show nothing.
    pub missing: usize,
    /// The files looked for of those missing, each once (mitcad#7827).
    pub missing_files: Vec<String>,
    /// References not loaded as they refer back to a drawing that holds
    /// them.
    pub loops: usize,
    /// Overlays of an attached drawing, which are not nested.
    pub overlays: usize,
}

impl Loading {
    /// What a person is told of it, in words: the references not found and
    /// those in a loop; `nested` for an attached drawing's own references.
    pub fn notes(&self, nested: bool) -> Vec<String> {
        let mut notes = Vec::new();
        let (whose, one_until, many_until) = if nested {
            ("of the attached drawing", "", "")
        } else {
            (
                "of the drawing",
                " until its file is there and it is reloaded",
                " until their files are there and they are reloaded",
            )
        };
        match self.missing {
            0 => {}
            1 => notes.push(format!(
                "1 external reference {whose} was not found: it shows nothing{one_until}."
            )),
            n => notes.push(format!(
                "{n} external references {whose} were not found: \
                 they show nothing{many_until}."
            )),
        }
        match self.loops {
            0 => {}
            1 => notes.push(format!(
                "1 external reference {whose} refers back to a drawing that holds it: \
                 it is not loaded."
            )),
            n => notes.push(format!(
                "{n} external references {whose} refer back to a drawing that holds them: \
                 they are not loaded."
            )),
        }
        notes
    }
}

/// The file a path names, compared as the same file however it is
/// written.
fn file_key(file: &Path) -> PathBuf {
    if let Ok(found) = std::fs::canonicalize(file) {
        return found;
    }
    let absolute = std::path::absolute(file);
    absolute.unwrap_or_else(|_| file.to_path_buf())
}

/// Whether a block is there and has no entities.
fn empty_block(d: &Drafting, h: Handle) -> bool {
    let blocks = &d.tables.blocks;
    blocks.get(h).is_some_and(|b| b.entities.is_empty())
}

/// [`read_drawing`]'s drafting alone.
fn read_file_drafting(file: &Path) -> Result<Drafting, String> {
    read_drawing(file).map(|(d, _)| d)
}

/// Loads each external reference of `d` (read from `file`) that has no
/// entities yet from its file, a relative path against `file`'s folder,
/// with its own attachments as nested references. In an attached drawing
/// (`nested`) its overlays are taken out first and a loop is refused in
/// words; in an opened one a reference in a loop is counted and left
/// empty. `chain` holds the files of the drawings loading this one.
fn load_references(
    d: &mut Drafting,
    file: &Path,
    read: &mut ReadDrawing<'_>,
    chain: &mut Vec<PathBuf>,
    nested: bool,
) -> Result<Loading, String> {
    let mut found = Loading::default();
    if nested {
        let overlays: Vec<Handle> = d
            .tables
            .blocks
            .iter()
            .filter(|b| is_xref(b) && b.overlay)
            .map(|b| b.handle)
            .collect();
        for h in overlays {
            if detach(d, h).is_ok() {
                found.overlays += 1;
            }
        }
    }
    let folder = file.parent().map(Path::to_path_buf);
    let mut tried: BTreeSet<Handle> = BTreeSet::new();
    let mut failed: BTreeMap<Handle, PathBuf> = BTreeMap::new();
    loop {
        // A reference loaded brings its nested ones: they come round too.
        let next: Vec<(Handle, String)> = d
            .tables
            .blocks
            .iter()
            .filter(|b| is_xref(b) && b.entities.is_empty() && !tried.contains(&b.handle))
            .map(|b| (b.handle, b.xref_path.clone()))
            .collect();
        if next.is_empty() {
            break;
        }
        for (h, path) in next {
            tried.insert(h);
            // Loaded meanwhile with a reference that holds it.
            if !empty_block(d, h) {
                continue;
            }
            let target = resolved(&path, folder.as_deref());
            let key = file_key(&target);
            if chain.contains(&key) {
                if nested {
                    return Err(LOOP.to_string());
                }
                found.loops += 1;
                continue;
            }
            let Ok(mut source) = read(&target) else {
                failed.insert(h, target);
                continue;
            };
            chain.push(key);
            let inner = load_references(&mut source, &target, read, chain, true);
            chain.pop();
            let inner = match inner {
                Ok(inner) => inner,
                Err(why) if nested => return Err(why),
                Err(_) => {
                    found.loops += 1;
                    continue;
                }
            };
            found.loaded += inner.loaded;
            found.overlays += inner.overlays;
            if reload(d, h, &source).is_err() {
                failed.insert(h, target);
                continue;
            }
            // What the file held, for Edit Reference (mitcad#5215).
            edit::set_stamp(d, h, &edit::file_stamp(&target));
            found.loaded += 1;
        }
    }
    for (_, target) in failed.iter().filter(|(h, _)| empty_block(d, **h)) {
        found.missing += 1;
        let file = std::path::absolute(target).unwrap_or_else(|_| target.clone());
        let file = file.to_string_lossy().into_owned();
        if !found.missing_files.contains(&file) {
            found.missing_files.push(file);
        }
    }
    Ok(found)
}

/// Loads the attachments of a drawing read from `file` for an external
/// reference as its nested references (mitcad#5192): each from its file
/// against `file`'s folder, with its own in turn; its overlays are taken
/// out, as the format nests no overlay. A reference whose file is not
/// found stays empty (counted); one that refers back to a drawing holding
/// it is refused in words.
pub fn nest(
    source: &mut Drafting,
    file: &Path,
    read: &mut ReadDrawing<'_>,
) -> Result<Loading, String> {
    let mut chain = vec![file_key(file)];
    load_references(source, file, read, &mut chain, true)
}

/// A drawing read for an external reference with its nested references.
#[derive(Clone, Debug)]
pub struct ReadReference {
    /// The drawing.
    pub drafting: Drafting,
    /// The reader's notes.
    pub notes: Vec<String>,
    /// What loading its nested references did.
    pub nested: Loading,
    /// What the file held ([`edit::file_stamp`], mitcad#5215): given to
    /// the reference loaded from it ([`edit::set_stamp`]).
    pub stamp: String,
}

impl ReadReference {
    /// The reader's notes, then what a person is told of the nested
    /// references ([`Loading::notes`]).
    pub fn all_notes(&self) -> Vec<String> {
        let mut notes = self.notes.clone();
        notes.extend(self.nested.notes(true));
        notes
    }
}

/// A drawing file read for an external reference ([`read_drawing`]) with
/// its attachments loaded as nested references ([`nest`]). Refused in
/// words for a loop of references.
pub fn read_reference(file: &Path) -> Result<ReadReference, String> {
    let stamp = edit::file_stamp(file);
    let (mut drafting, notes) = read_drawing(file)?;
    let nested = nest(&mut drafting, file, &mut read_file_drafting)?;
    Ok(ReadReference {
        drafting,
        notes,
        nested,
        stamp,
    })
}

/// Loads the external references of a drawing just read from `file`
/// (mitcad#5192): the file names their blocks and dependent entries
/// without their entities; each is loaded from its file (a relative path
/// against `file`'s folder), its attachments as nested references. One
/// whose file is not found, or that refers back to a drawing holding it,
/// stays empty and is counted.
pub fn load_opened(d: &mut Drafting, file: &Path, read: &mut ReadDrawing<'_>) -> Loading {
    let mut chain = vec![file_key(file)];
    load_references(d, file, read, &mut chain, false).unwrap_or_default()
}

/// [`load_opened`] reading the references' files with [`read_drawing`].
pub fn load_opened_files(d: &mut Drafting, file: &Path) -> Loading {
    load_opened(d, file, &mut read_file_drafting)
}

// Clipping (mitcad#5215).
pub mod clip;
// Open Reference and a reference edited in place, saved back into its
// file (mitcad#5215).
pub mod edit;

#[cfg(test)]
mod tests;
