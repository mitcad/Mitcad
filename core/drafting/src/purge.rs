// SPDX-License-Identifier: MIT
//! Purge (mitcad#4757): removes the table entries and blocks nothing in a
//! drawing uses, and, when asked, zero-length geometry and empty texts.
//!
//! An entry is used when an entity of a space or of a block names it (its
//! layer, line type, text, dimension, multiline, multileader or table
//! style, the block a reference shows, an image's definition), when
//! another entry that stays names it (a layer's line type, a dimension
//! style's text style and arrow block, a multileader style's text style
//! and blocks, a table style's text styles, a multiline style's line
//! types, a line type's text style), when it is the current one, when a
//! hard pointer of data MitCad keeps as the file has it (raw objects,
//! entities MitCad does not read, other applications' extended data,
//! dimension and style variables) points at it, when a header or
//! dictionary variable names it, or when the drawing outside its
//! drafting data uses it (the layers its sheets' model space views
//! freeze, given by the caller). A dimension style's child (`ISO-25$2`)
//! goes and stays with its parent.
//!
//! Purging goes on until nothing more goes: a block only an unused block
//! held goes in the next round, and so do the layers, line types and
//! styles its entities used. A group goes when none of its entities is
//! left.
//!
//! Never purged: layer 0 and `Defpoints`, the line types `Continuous`,
//! `ByLayer` and `ByBlock`, the styles named `Standard`, the model and
//! paper space blocks, external references (mitcad#4755's), the block
//! being edited, entries without a name.
//!
//! Zero-length geometry (lines, polylines, circles, arcs, ellipses and
//! splines without extent) and empty texts are erased from the spaces
//! only, not from blocks, and only when asked.
//!
//! Purge looks at every entity of the drawing, its spaces' and its
//! blocks', in each round: it is a whole-drawing command, as saving is.

use std::collections::{BTreeMap, BTreeSet};
use std::iter;

use serde::{Deserialize, Serialize};

use crate::clipboard::Needs;
use crate::entity::{Entity, EntityKind};
use crate::handle::Handle;
use crate::inquiry::{Report, ReportRow};
use crate::properties::GeometryValue;
use crate::raw::{Attached, RawGroup};
use crate::space::{Drafting, SpaceId};
use crate::tables::{DxfValue, Table, TableEntry};
use crate::text::plain_mtext;

/// What Purge can remove.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PurgeKind {
    Layers,
    Linetypes,
    TextStyles,
    DimStyles,
    Blocks,
    MlineStyles,
    MleaderStyles,
    TableStyles,
    Groups,
    ZeroLength,
    EmptyTexts,
}

impl PurgeKind {
    /// Every kind, in the order the command offers them.
    pub const ALL: [PurgeKind; 11] = [
        PurgeKind::Layers,
        PurgeKind::Linetypes,
        PurgeKind::TextStyles,
        PurgeKind::DimStyles,
        PurgeKind::Blocks,
        PurgeKind::MlineStyles,
        PurgeKind::MleaderStyles,
        PurgeKind::TableStyles,
        PurgeKind::Groups,
        PurgeKind::ZeroLength,
        PurgeKind::EmptyTexts,
    ];

    /// The named entries: what Purge's All takes (zero-length geometry
    /// and empty texts are asked for apart, as established drafting
    /// programs do).
    pub const NAMED: [PurgeKind; 9] = [
        PurgeKind::Layers,
        PurgeKind::Linetypes,
        PurgeKind::TextStyles,
        PurgeKind::DimStyles,
        PurgeKind::Blocks,
        PurgeKind::MlineStyles,
        PurgeKind::MleaderStyles,
        PurgeKind::TableStyles,
        PurgeKind::Groups,
    ];

    /// What the JSON calls it (`text_styles`).
    pub fn id(self) -> &'static str {
        match self {
            PurgeKind::Layers => "layers",
            PurgeKind::Linetypes => "linetypes",
            PurgeKind::TextStyles => "text_styles",
            PurgeKind::DimStyles => "dim_styles",
            PurgeKind::Blocks => "blocks",
            PurgeKind::MlineStyles => "mline_styles",
            PurgeKind::MleaderStyles => "mleader_styles",
            PurgeKind::TableStyles => "table_styles",
            PurgeKind::Groups => "groups",
            PurgeKind::ZeroLength => "zero_length",
            PurgeKind::EmptyTexts => "empty_texts",
        }
    }

    /// What the UI calls it (`Text Styles`).
    pub fn name(self) -> &'static str {
        match self {
            PurgeKind::Layers => "Layers",
            PurgeKind::Linetypes => "Line Types",
            PurgeKind::TextStyles => "Text Styles",
            PurgeKind::DimStyles => "Dimension Styles",
            PurgeKind::Blocks => "Blocks",
            PurgeKind::MlineStyles => "Multiline Styles",
            PurgeKind::MleaderStyles => "Multileader Styles",
            PurgeKind::TableStyles => "Table Styles",
            PurgeKind::Groups => "Groups",
            PurgeKind::ZeroLength => "Zero-Length Geometry",
            PurgeKind::EmptyTexts => "Empty Texts",
        }
    }

    /// The kind of an id; None for anything else.
    pub fn from_id(id: &str) -> Option<PurgeKind> {
        PurgeKind::ALL.into_iter().find(|k| k.id() == id)
    }

    /// Whether it erases entities rather than table entries.
    pub fn erases_entities(self) -> bool {
        matches!(self, PurgeKind::ZeroLength | PurgeKind::EmptyTexts)
    }
}

/// What to purge.
#[derive(Clone, Debug, PartialEq)]
pub struct PurgeOptions {
    /// The kinds to purge.
    pub kinds: BTreeSet<PurgeKind>,
    /// The names to purge, with `*` for any characters and `?` for one,
    /// in any case; every name when empty. Entities (zero-length geometry,
    /// empty texts) have no name: the names leave them alone.
    pub names: Vec<String>,
}

impl Default for PurgeOptions {
    /// Every named entry (Purge's All).
    fn default() -> Self {
        PurgeOptions {
            kinds: PurgeKind::NAMED.into_iter().collect(),
            names: Vec::new(),
        }
    }
}

impl PurgeOptions {
    /// Every kind, zero-length geometry and empty texts too.
    pub fn everything() -> PurgeOptions {
        PurgeOptions {
            kinds: PurgeKind::ALL.into_iter().collect(),
            names: Vec::new(),
        }
    }

    /// The names of a typed list: comma-separated patterns; `*` or
    /// nothing for every name.
    pub fn names_of(typed: &str) -> Vec<String> {
        let names: Vec<String> = typed
            .split(',')
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_string)
            .collect();
        if names.iter().any(|n| n == "*") {
            Vec::new()
        } else {
            names
        }
    }

    fn takes(&self, name: &str) -> bool {
        self.names.is_empty() || self.names.iter().any(|p| wildcard(p, name))
    }
}

/// An entry or an entity Purge removed.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PurgedEntry {
    /// Its handle (for agents; the UI shows none).
    pub handle: Handle,
    /// Its name; empty for an entity.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
}

/// What Purge removed, by kind.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Purged {
    pub removed: BTreeMap<PurgeKind, Vec<PurgedEntry>>,
}

impl Purged {
    /// How many of a kind went.
    pub fn count(&self, kind: PurgeKind) -> usize {
        self.removed.get(&kind).map_or(0, Vec::len)
    }

    /// How many went in all.
    pub fn total(&self) -> usize {
        self.removed.values().map(Vec::len).sum()
    }

    /// The report: how many went of each kind asked for, the total first.
    pub fn report(&self, kinds: &BTreeSet<PurgeKind>) -> Report {
        let mut rows = vec![ReportRow {
            key: "purged".to_string(),
            name: "Purged".to_string(),
            shown: self.total().to_string(),
            value: GeometryValue::Number(self.total() as f64),
            main: true,
        }];
        for kind in PurgeKind::ALL.into_iter().filter(|k| kinds.contains(k)) {
            let n = self.count(kind);
            rows.push(ReportRow {
                key: kind.id().to_string(),
                name: kind.name().to_string(),
                shown: n.to_string(),
                value: GeometryValue::Number(n as f64),
                main: false,
            });
        }
        Report {
            kind: "purge".to_string(),
            rows,
            groups: Vec::new(),
        }
    }

    /// What the command line says: how many went, in words.
    pub fn note(&self) -> String {
        match self.total() {
            0 => "Nothing unused to purge.".to_string(),
            1 => "Purged 1 unused item.".to_string(),
            n => format!("Purged {n} unused items."),
        }
    }

    fn add(&mut self, kind: PurgeKind, entries: Vec<PurgedEntry>) {
        if !entries.is_empty() {
            self.removed.entry(kind).or_default().extend(entries);
        }
    }
}

/// Whether a name matches a pattern: `*` any characters, `?` one, in any
/// case.
pub fn wildcard(pattern: &str, name: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let n: Vec<char> = name.to_lowercase().chars().collect();
    // The last star's place in the pattern and in the name, to go back to.
    let (mut pi, mut ni) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while ni < n.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == n[ni]) {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some((pi, ni));
            pi += 1;
        } else if let Some((sp, sn)) = star {
            pi = sp + 1;
            ni = sn + 1;
            star = Some((sp, sn + 1));
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|c| *c == '*')
}

/// Purges a drawing: removes what `options` asks for that nothing uses,
/// round after round until nothing more goes. `used_outside`: the
/// entries the drawing uses outside its drafting data.
pub fn purge(
    drafting: &mut Drafting,
    options: &PurgeOptions,
    used_outside: &BTreeSet<Handle>,
) -> Purged {
    let mut purged = Purged::default();
    if options.kinds.contains(&PurgeKind::ZeroLength) {
        let gone = erase_where(drafting, zero_length);
        purged.add(PurgeKind::ZeroLength, gone);
    }
    if options.kinds.contains(&PurgeKind::EmptyTexts) {
        let gone = erase_where(drafting, empty_text);
        purged.add(PurgeKind::EmptyTexts, gone);
    }
    loop {
        let used = Used::of(drafting, used_outside);
        let round = purge_round(drafting, options, &used);
        if round.total() == 0 {
            break;
        }
        for (kind, entries) in round.removed {
            purged.add(kind, entries);
        }
    }
    purged
}

/// What a purge with every kind would remove, the drawing left as it is
/// (the `drafting_purgeable` query).
pub fn purgeable(drafting: &Drafting, used_outside: &BTreeSet<Handle>) -> Purged {
    let mut copy = drafting.clone();
    purge(&mut copy, &PurgeOptions::everything(), used_outside)
}

/// What the drawing uses: the entries named, the handles pointed at and
/// the names its variables give.
#[derive(Default)]
struct Used {
    needs: Needs,
    pointed: BTreeSet<Handle>,
    names: BTreeSet<String>,
}

impl Used {
    fn of(d: &Drafting, outside: &BTreeSet<Handle>) -> Used {
        let mut u = Used::default();
        u.pointed.extend(outside.iter().copied());
        for space in iter::once(&d.model).chain(d.papers.values()) {
            for e in space.iter() {
                u.entity(e);
            }
        }
        let t = &d.tables;
        for b in t.blocks.iter() {
            for e in b.entities.iter() {
                u.entity(e);
            }
            u.attached(&b.attached);
            u.raw(&b.record);
        }
        for l in t.layers.iter() {
            u.needs.linetypes.insert(l.linetype);
            u.attached(&l.attached);
        }
        for l in t.linetypes.iter() {
            u.needs
                .text_styles
                .extend(l.elements.iter().map(|el| el.style));
            u.attached(&l.attached);
        }
        for s in t.text_styles.iter() {
            u.attached(&s.attached);
        }
        for s in t.dim_styles.iter() {
            u.needs.text_styles.insert(s.text_style);
            u.needs.blocks.extend(s.arrow_block);
            u.extra(&s.extra);
            u.attached(&s.attached);
        }
        for s in t.mline_styles.iter() {
            for el in &s.elements {
                u.needs.linetype(el.linetype);
            }
            u.attached(&s.attached);
        }
        for s in t.mleader_styles.iter() {
            u.needs.text_styles.extend(s.text_style);
            u.needs.blocks.extend(s.arrow);
            u.needs.blocks.extend(s.block);
            u.extra(&s.extra);
            u.attached(&s.attached);
        }
        for s in t.table_styles.iter() {
            u.needs
                .text_styles
                .extend(s.cells.iter().map(|c| c.text_style));
            u.extra(&s.extra);
            u.attached(&s.attached);
        }
        for o in d.objects.iter() {
            u.raw(&o.groups);
            // A dictionary variable (the current multileader or table
            // style) names its entry.
            if o.kind == "DICTIONARYVAR" {
                u.names.extend(
                    o.groups
                        .iter()
                        .filter(|g| g.code() == 1)
                        .map(|g| g.value().to_lowercase()),
                );
            }
        }
        for var in &d.header.others {
            for g in &var.groups {
                if (1..=9).contains(&g.code()) {
                    u.names.insert(g.value().to_lowercase());
                }
            }
            u.raw(&var.groups);
        }
        u.needs.layers.insert(t.current_layer);
        u.needs.text_styles.insert(t.current_text_style);
        u.needs.dim_styles.insert(t.current_dim_style);
        if let Some(isolation) = &t.isolation {
            u.needs.layers.insert(isolation.current);
        }
        if let Some(edit) = &t.block_edit {
            u.needs.blocks.insert(edit.block);
        }
        // A dimension style's children go and stay with their parent.
        for s in t.dim_styles.iter() {
            let Some((parent, _)) = s.name.split_once('$') else {
                continue;
            };
            let Some(parent) = t.dim_styles.by_name(parent) else {
                continue;
            };
            if u.uses(s.handle, &s.name, &u.needs.dim_styles) {
                u.needs.dim_styles.insert(parent.handle);
            }
        }
        for s in t.dim_styles.iter() {
            let Some((parent, _)) = s.name.split_once('$') else {
                continue;
            };
            if t.dim_styles
                .by_name(parent)
                .is_some_and(|p| u.needs.dim_styles.contains(&p.handle))
            {
                u.needs.dim_styles.insert(s.handle);
            }
        }
        u
    }

    fn entity(&mut self, e: &Entity) {
        self.needs.entity(e);
        self.attached(&e.common.attached);
        match &e.kind {
            EntityKind::Viewport(v) => self.needs.layers.extend(v.frozen_layers.iter().copied()),
            EntityKind::Unknown(r) => {
                self.raw(&r.groups);
                for f in &r.followers {
                    self.raw(&f.groups);
                }
            }
            _ => {}
        }
    }

    fn attached(&mut self, attached: &Attached) {
        for x in &attached.xdata {
            for g in &x.groups {
                if g.code() == 1005 {
                    self.pointed.extend(Handle::parse_hex(g.value()));
                }
            }
        }
    }

    /// Hard pointers (DXF 340 to 349) and plot style pointers (390) of
    /// data kept as the file has it.
    fn raw(&mut self, groups: &[RawGroup]) {
        for g in groups {
            if (340..=349).contains(&g.code()) || g.code() == 390 {
                self.pointed.extend(Handle::parse_hex(g.value()));
            }
        }
    }

    fn extra(&mut self, extra: &BTreeMap<u16, DxfValue>) {
        for (code, value) in extra {
            if let DxfValue::Text(text) = value
                && (340..=349).contains(code)
            {
                self.pointed.extend(Handle::parse_hex(text));
            }
        }
    }

    /// Whether an entry is used: named by what stays, pointed at, or
    /// named by a variable.
    fn uses(&self, handle: Handle, name: &str, named: &BTreeSet<Handle>) -> bool {
        named.contains(&handle)
            || self.pointed.contains(&handle)
            || self.names.contains(&name.to_lowercase())
    }
}

/// Names never purged, by kind (lowercase).
fn kept_name(kind: PurgeKind, name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.is_empty()
        || match kind {
            PurgeKind::Layers => lower == "0" || lower == "defpoints",
            PurgeKind::Linetypes => matches!(lower.as_str(), "continuous" | "bylayer" | "byblock"),
            PurgeKind::Blocks => {
                lower.starts_with("*model_space") || lower.starts_with("*paper_space")
            }
            PurgeKind::TextStyles
            | PurgeKind::DimStyles
            | PurgeKind::MlineStyles
            | PurgeKind::MleaderStyles
            | PurgeKind::TableStyles => lower == "standard",
            _ => false,
        }
}

/// The unused entries of a table that the options take.
fn unused<T: TableEntry>(
    table: &Table<T>,
    kind: PurgeKind,
    named: &BTreeSet<Handle>,
    used: &Used,
    options: &PurgeOptions,
    also_kept: impl Fn(&T) -> bool,
) -> Vec<PurgedEntry> {
    table
        .iter()
        .filter(|e| !used.uses(e.handle(), e.name(), named))
        .filter(|e| !kept_name(kind, e.name()) && !also_kept(*e))
        .filter(|e| options.takes(e.name()))
        .map(|e| PurgedEntry {
            handle: e.handle(),
            name: e.name().to_string(),
        })
        .collect()
}

fn remove_from<T: TableEntry>(table: &mut Table<T>, entries: &[PurgedEntry]) {
    for e in entries {
        table.remove(e.handle);
    }
}

/// One round: every unused entry of the kinds asked for goes.
fn purge_round(d: &mut Drafting, options: &PurgeOptions, used: &Used) -> Purged {
    let mut round = Purged::default();
    let asked = |k: PurgeKind| options.kinds.contains(&k);
    let t = &d.tables;
    let n = &used.needs;
    let layers = if asked(PurgeKind::Layers) {
        unused(
            &t.layers,
            PurgeKind::Layers,
            &n.layers,
            used,
            options,
            |_| false,
        )
    } else {
        Vec::new()
    };
    let linetypes = if asked(PurgeKind::Linetypes) {
        unused(
            &t.linetypes,
            PurgeKind::Linetypes,
            &n.linetypes,
            used,
            options,
            |_| false,
        )
    } else {
        Vec::new()
    };
    let text_styles = if asked(PurgeKind::TextStyles) {
        unused(
            &t.text_styles,
            PurgeKind::TextStyles,
            &n.text_styles,
            used,
            options,
            |_| false,
        )
    } else {
        Vec::new()
    };
    let dim_styles = if asked(PurgeKind::DimStyles) {
        unused(
            &t.dim_styles,
            PurgeKind::DimStyles,
            &n.dim_styles,
            used,
            options,
            |_| false,
        )
    } else {
        Vec::new()
    };
    let blocks = if asked(PurgeKind::Blocks) {
        unused(
            &t.blocks,
            PurgeKind::Blocks,
            &n.blocks,
            used,
            options,
            |b| !b.xref_path.is_empty(),
        )
    } else {
        Vec::new()
    };
    let mline_styles = if asked(PurgeKind::MlineStyles) {
        unused(
            &t.mline_styles,
            PurgeKind::MlineStyles,
            &n.mline_styles,
            used,
            options,
            |_| false,
        )
    } else {
        Vec::new()
    };
    let mleader_styles = if asked(PurgeKind::MleaderStyles) {
        unused(
            &t.mleader_styles,
            PurgeKind::MleaderStyles,
            &n.mleader_styles,
            used,
            options,
            |_| false,
        )
    } else {
        Vec::new()
    };
    let table_styles = if asked(PurgeKind::TableStyles) {
        unused(
            &t.table_styles,
            PurgeKind::TableStyles,
            &n.table_styles,
            used,
            options,
            |_| false,
        )
    } else {
        Vec::new()
    };
    let groups = if asked(PurgeKind::Groups) {
        empty_groups(d, options)
    } else {
        Vec::new()
    };
    let t = d.tables_mut();
    remove_from(&mut t.layers, &layers);
    remove_from(&mut t.linetypes, &linetypes);
    remove_from(&mut t.text_styles, &text_styles);
    remove_from(&mut t.dim_styles, &dim_styles);
    remove_from(&mut t.blocks, &blocks);
    remove_from(&mut t.mline_styles, &mline_styles);
    remove_from(&mut t.mleader_styles, &mleader_styles);
    remove_from(&mut t.table_styles, &table_styles);
    remove_from(&mut t.groups, &groups);
    if !layers.is_empty() {
        // The layer states kept for Layer Previous and isolation forget
        // the layers that went.
        let gone: BTreeSet<Handle> = layers.iter().map(|e| e.handle).collect();
        if let Some(isolation) = &mut t.isolation {
            isolation.layers.retain(|s| !gone.contains(&s.handle));
        }
        for snapshot in &mut t.layer_history {
            snapshot.layers.retain(|s| !gone.contains(&s.handle));
        }
    }
    round.add(PurgeKind::Layers, layers);
    round.add(PurgeKind::Linetypes, linetypes);
    round.add(PurgeKind::TextStyles, text_styles);
    round.add(PurgeKind::DimStyles, dim_styles);
    round.add(PurgeKind::Blocks, blocks);
    round.add(PurgeKind::MlineStyles, mline_styles);
    round.add(PurgeKind::MleaderStyles, mleader_styles);
    round.add(PurgeKind::TableStyles, table_styles);
    round.add(PurgeKind::Groups, groups);
    round
}

/// The groups none of whose entities is left.
fn empty_groups(d: &Drafting, options: &PurgeOptions) -> Vec<PurgedEntry> {
    if d.tables.groups.is_empty() {
        return Vec::new();
    }
    let exists = |h: Handle| {
        d.model.contains(h)
            || d.papers.values().any(|s| s.contains(h))
            || d.tables.blocks.iter().any(|b| b.entities.contains(h))
    };
    d.tables
        .groups
        .iter()
        .filter(|g| !g.entities.iter().any(|h| exists(*h)))
        .filter(|g| options.takes(&g.name))
        .map(|g| PurgedEntry {
            handle: g.handle,
            name: g.name.clone(),
        })
        .collect()
}

/// Erases the entities of the spaces (not of blocks) that `what` picks.
fn erase_where(d: &mut Drafting, what: fn(&Entity) -> bool) -> Vec<PurgedEntry> {
    let spaces: Vec<SpaceId> = iter::once(SpaceId::Model)
        .chain(d.papers.keys().cloned().map(SpaceId::Paper))
        .collect();
    let mut gone = Vec::new();
    for id in spaces {
        let Some(store) = d.space_mut(&id) else {
            continue;
        };
        let handles: Vec<Handle> = store.iter().filter(|e| what(e)).map(|e| e.handle).collect();
        if handles.is_empty() {
            continue;
        }
        store.remove_many(&handles);
        gone.extend(handles.into_iter().map(|handle| PurgedEntry {
            handle,
            name: String::new(),
        }));
    }
    gone
}

/// Lengths below this are none.
const NO_LENGTH: f64 = 1e-9;

fn same(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() <= NO_LENGTH && (a[1] - b[1]).abs() <= NO_LENGTH
}

/// Whether an entity is geometry without extent: a line whose ends meet,
/// a polyline whose vertices are one point, a circle or an arc without
/// radius, an ellipse without axis, a spline whose points are one.
pub fn zero_length(e: &Entity) -> bool {
    match &e.kind {
        EntityKind::Line(l) => same(l.start, l.end),
        EntityKind::Polyline(p) => p
            .vertices
            .first()
            .is_some_and(|first| p.vertices.iter().all(|v| same(v.at, first.at))),
        EntityKind::Circle(c) => c.radius.abs() <= NO_LENGTH,
        EntityKind::Arc(a) => a.radius.abs() <= NO_LENGTH,
        EntityKind::Ellipse(el) => same(el.major_axis, [0.0, 0.0]),
        EntityKind::Spline(s) => {
            let mut points = s.control.iter().chain(s.fit.iter());
            match points.next() {
                Some(first) => points.all(|p| same(*p, *first)),
                None => false,
            }
        }
        _ => false,
    }
}

/// Whether an entity is a text with nothing to show: a single-line or
/// multiline text of spaces alone.
pub fn empty_text(e: &Entity) -> bool {
    match &e.kind {
        EntityKind::Text(t) => t.text.trim().is_empty(),
        EntityKind::MText(m) => plain_mtext(&m.text).trim().is_empty(),
        _ => false,
    }
}

#[cfg(test)]
#[path = "purge/tests.rs"]
mod tests;
