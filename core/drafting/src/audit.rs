// SPDX-License-Identifier: MIT
//! Audit (mitcad#4757): finds what is wrong in a drawing and, when asked,
//! fixes it, each defect named in words.
//!
//! What it finds and how it fixes it:
//!
//! - the next handle already given out: moved past every handle;
//! - layer 0 missing: made again;
//! - a current layer, text style or dimension style that does not exist:
//!   layer 0 and the `Standard` styles (made when missing) become current;
//! - blocks that hold themselves, through other blocks or directly: the
//!   references that close the circle are erased from the block;
//! - entities with invalid geometry (a coordinate that is no number, a
//!   negative radius, a polyline without vertices, a line through no
//!   direction, a reference scaled by zero): erased;
//! - block references to a block that does not exist, images whose
//!   definition does not exist: erased;
//! - entities on a layer that does not exist: moved to layer 0;
//! - entities with a line type that does not exist: their line type by
//!   layer;
//! - texts and attributes with a text style that does not exist, and
//!   dimensions, leaders and tolerances with a dimension style that does
//!   not exist: the current one;
//! - multilines, multileaders and tables with a style that does not
//!   exist: the `Standard` one (or the first), left when there is none;
//! - a dimension's, a table's or a multileader's block that does not
//!   exist: dropped (drawn from its definition);
//! - styles and layers naming an entry that does not exist (a layer's or
//!   a multiline style's line type, a style's text style, an arrow
//!   block): `Continuous`, the current text style, by layer, no block;
//! - references to entities that do not exist (a group's members, a
//!   hatch's boundary objects, a leader's annotation, an entity's
//!   constraints): dropped;
//! - constraints on entities that do not exist: deleted.
//!
//! The check alone works on a copy: the drawing is left as it is.
//! Audit looks at every entity of the drawing, its spaces' and its
//! blocks', once: it is a whole-drawing command, as saving is.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::iter;
use std::sync::Arc;

use serde::Serialize;

use mitcad_geom2d::geometry::P2;

use crate::blocks::holds;
use crate::constraint;
use crate::entity::{Color, Entity, EntityKind, LinetypeRef, Lineweight};
use crate::handle::Handle;
use crate::inquiry::{Report, ReportRow};
use crate::kinds::MLeaderContent;
use crate::properties::GeometryValue;
use crate::raw::Attached;
use crate::space::{Drafting, SpaceId};
use crate::tables::{DimStyle, Layer, Table, TableEntry, TextStyle};

/// A kind of defect Audit finds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Defect {
    HandleSeed,
    MissingLayerZero,
    MissingCurrent,
    SelfHoldingBlock,
    InvalidGeometry,
    MissingBlock,
    MissingImage,
    MissingLayer,
    MissingLinetype,
    MissingTextStyle,
    MissingDimStyle,
    MissingStyle,
    MissingEntryOfEntry,
    MissingEntity,
    LostConstraint,
}

impl Defect {
    /// Every defect, in the order the report gives them.
    pub const ALL: [Defect; 15] = [
        Defect::HandleSeed,
        Defect::MissingLayerZero,
        Defect::MissingCurrent,
        Defect::SelfHoldingBlock,
        Defect::InvalidGeometry,
        Defect::MissingBlock,
        Defect::MissingImage,
        Defect::MissingLayer,
        Defect::MissingLinetype,
        Defect::MissingTextStyle,
        Defect::MissingDimStyle,
        Defect::MissingStyle,
        Defect::MissingEntryOfEntry,
        Defect::MissingEntity,
        Defect::LostConstraint,
    ];

    /// What the JSON calls it.
    pub fn id(self) -> &'static str {
        match self {
            Defect::HandleSeed => "handle_seed",
            Defect::MissingLayerZero => "missing_layer_zero",
            Defect::MissingCurrent => "missing_current",
            Defect::SelfHoldingBlock => "self_holding_block",
            Defect::InvalidGeometry => "invalid_geometry",
            Defect::MissingBlock => "missing_block",
            Defect::MissingImage => "missing_image",
            Defect::MissingLayer => "missing_layer",
            Defect::MissingLinetype => "missing_linetype",
            Defect::MissingTextStyle => "missing_text_style",
            Defect::MissingDimStyle => "missing_dim_style",
            Defect::MissingStyle => "missing_style",
            Defect::MissingEntryOfEntry => "missing_entry_of_entry",
            Defect::MissingEntity => "missing_entity",
            Defect::LostConstraint => "lost_constraint",
        }
    }

    /// What it is, in words, as the report names it.
    pub fn name(self) -> &'static str {
        match self {
            Defect::HandleSeed => "Next handle already in use",
            Defect::MissingLayerZero => "Layer 0 missing",
            Defect::MissingCurrent => "Current layer or style missing",
            Defect::SelfHoldingBlock => "Blocks holding themselves",
            Defect::InvalidGeometry => "Entities with invalid geometry",
            Defect::MissingBlock => "References to a missing block",
            Defect::MissingImage => "Images without their definition",
            Defect::MissingLayer => "Entities on a missing layer",
            Defect::MissingLinetype => "Entities with a missing line type",
            Defect::MissingTextStyle => "Texts with a missing text style",
            Defect::MissingDimStyle => "Dimensions with a missing style",
            Defect::MissingStyle => "Multilines, multileaders or tables with a missing style",
            Defect::MissingEntryOfEntry => "Layers or styles naming a missing entry",
            Defect::MissingEntity => "References to missing entities",
            Defect::LostConstraint => "Constraints on missing entities",
        }
    }
}

/// What Audit found and whether it fixed it.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Audited {
    /// The defects found, each with the handles of what has it (for
    /// agents; the UI shows none): an entity, a table entry, a block, a
    /// group, a constraint; none for the next handle.
    pub found: BTreeMap<Defect, Vec<Handle>>,
    /// Whether the drawing was fixed.
    pub fixed: bool,
    /// What was found but could not be fixed (a multiline whose drawing
    /// has no multiline style at all), by its handle.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub left: BTreeSet<Handle>,
}

impl Audited {
    /// How many of a defect were found.
    pub fn count(&self, defect: Defect) -> usize {
        self.found.get(&defect).map_or(0, |h| h.len().max(1))
    }

    /// How many defects were found in all.
    pub fn total(&self) -> usize {
        Defect::ALL.into_iter().map(|d| self.count(d)).sum()
    }

    fn add(&mut self, defect: Defect, handle: Handle) {
        self.found.entry(defect).or_default().push(handle);
    }

    /// The report: how many defects of each kind, the total first, each
    /// shown found or fixed.
    pub fn report(&self) -> Report {
        let total = self.total();
        let mut rows = vec![ReportRow {
            key: "defects".to_string(),
            name: "Defects found".to_string(),
            shown: total.to_string(),
            value: GeometryValue::Number(total as f64),
            main: true,
        }];
        for defect in Defect::ALL {
            let n = self.count(defect);
            if n == 0 {
                continue;
            }
            let left = self
                .found
                .get(&defect)
                .map_or(0, |hs| hs.iter().filter(|h| self.left.contains(*h)).count());
            let shown = match (self.fixed, left) {
                (false, _) => format!("{n} found"),
                (true, 0) => format!("{n} fixed"),
                (true, left) => format!("{n} found, {} fixed", n - left),
            };
            rows.push(ReportRow {
                key: defect.id().to_string(),
                name: defect.name().to_string(),
                shown,
                value: GeometryValue::Number(n as f64),
                main: false,
            });
        }
        Report {
            kind: "audit".to_string(),
            rows,
            groups: Vec::new(),
        }
    }

    /// What the command line says, in words.
    pub fn note(&self) -> String {
        match (self.total(), self.fixed) {
            (0, _) => "Audit found no defects.".to_string(),
            (1, true) => "Audit found 1 defect and fixed it.".to_string(),
            (1, false) => "Audit found 1 defect; nothing was changed.".to_string(),
            (n, true) => format!("Audit found {n} defects and fixed them."),
            (n, false) => format!("Audit found {n} defects; nothing was changed."),
        }
    }
}

/// Audits a drawing: fixes it when `fix`, else only says what is wrong
/// (the drawing left as it is).
pub fn audit(drafting: &mut Drafting, fix: bool) -> Audited {
    if fix {
        let mut audited = audit_and_fix(drafting);
        audited.fixed = true;
        audited
    } else {
        let mut copy = drafting.clone();
        audit_and_fix(&mut copy)
    }
}

/// What a check alone finds, the drawing left as it is.
pub fn check(drafting: &Drafting) -> Audited {
    let mut copy = drafting.clone();
    audit_and_fix(&mut copy)
}

/// What an entity can be fixed with.
enum Fix {
    Keep,
    Replace(Box<Entity>),
    Erase,
}

/// The entries a defect's fix points at, made when missing (their
/// handles taken past every handle in use, so that a check that finds
/// nothing changes nothing).
struct Fallbacks {
    layer0: Handle,
    new_layer0: bool,
    text: Handle,
    new_text: bool,
    text_used: bool,
    dim: Handle,
    new_dim: bool,
    dim_used: bool,
    mline: Option<Handle>,
    mleader: Option<Handle>,
    table: Option<Handle>,
}

fn standard_or_first<T: TableEntry>(table: &Table<T>) -> Option<Handle> {
    table
        .by_name("Standard")
        .or_else(|| table.iter().find(|e| !e.name().is_empty()))
        .map(TableEntry::handle)
}

impl Fallbacks {
    fn of(d: &Drafting) -> Fallbacks {
        let t = &d.tables;
        let next = d.seed.peek().0;
        let (layer0, new_layer0) = match t.layers.by_name("0") {
            Some(l) => (l.handle, false),
            None => (Handle(next), true),
        };
        let (text, new_text) = if t.text_styles.contains(t.current_text_style) {
            (t.current_text_style, false)
        } else {
            match standard_or_first(&t.text_styles) {
                Some(h) => (h, false),
                None => (Handle(next + 1), true),
            }
        };
        let (dim, new_dim) = if t.dim_styles.contains(t.current_dim_style) {
            (t.current_dim_style, false)
        } else {
            match standard_or_first(&t.dim_styles) {
                Some(h) => (h, false),
                None => (Handle(next + 2), true),
            }
        };
        Fallbacks {
            layer0,
            new_layer0,
            text,
            new_text,
            text_used: false,
            dim,
            new_dim,
            dim_used: false,
            mline: standard_or_first(&t.mline_styles),
            mleader: standard_or_first(&t.mleader_styles),
            table: standard_or_first(&t.table_styles),
        }
    }

    fn dim(&mut self) -> Handle {
        self.dim_used = true;
        // A new dimension style names the text style.
        self.text_used = true;
        self.dim
    }
}

fn finite(p: P2) -> bool {
    p[0].is_finite() && p[1].is_finite()
}

/// Whether an entity's geometry cannot be drawn: a coordinate or a size
/// that is no number, a negative radius, a polyline without vertices, an
/// ellipse without axis ratio, a spline without points, a construction
/// line or ray without direction, a block reference scaled by zero.
pub fn invalid_geometry(kind: &EntityKind) -> bool {
    match kind {
        EntityKind::Line(l) => !finite(l.start) || !finite(l.end),
        EntityKind::Polyline(p) => {
            p.vertices.is_empty()
                || p.vertices
                    .iter()
                    .any(|v| !finite(v.at) || !v.bulge.is_finite())
        }
        EntityKind::Circle(c) => !finite(c.center) || !c.radius.is_finite() || c.radius < 0.0,
        EntityKind::Arc(a) => {
            !finite(a.center)
                || !a.radius.is_finite()
                || a.radius < 0.0
                || !a.start_angle.is_finite()
                || !a.end_angle.is_finite()
        }
        EntityKind::Ellipse(e) => {
            !finite(e.center)
                || !finite(e.major_axis)
                || !e.ratio.is_finite()
                || e.ratio <= 0.0
                || !e.start.is_finite()
                || !e.end.is_finite()
        }
        EntityKind::Spline(s) => {
            (s.control.is_empty() && s.fit.is_empty())
                || !s.control.iter().chain(s.fit.iter()).all(|p| finite(*p))
                || !s
                    .knots
                    .iter()
                    .chain(s.weights.iter())
                    .all(|v| v.is_finite())
        }
        EntityKind::Point(p) => !finite(p.at),
        EntityKind::XLine(l) | EntityKind::Ray(l) => {
            !finite(l.base) || !finite(l.direction) || l.direction == [0.0, 0.0]
        }
        EntityKind::Text(t) => !finite(t.at) || !t.height.is_finite() || !t.rotation.is_finite(),
        EntityKind::MText(m) => !finite(m.at) || !m.height.is_finite(),
        EntityKind::Insert(i) => {
            !finite(i.at)
                || !finite(i.scale)
                || i.scale[0] == 0.0
                || i.scale[1] == 0.0
                || !i.rotation.is_finite()
        }
        _ => false,
    }
}

/// The entities' checks: what each has and how it is fixed.
struct Scan<'a> {
    d: &'a Drafting,
    /// Every entity's handle, the spaces' and the blocks'.
    exists: HashSet<Handle>,
    fb: Fallbacks,
    out: Audited,
}

impl Scan<'_> {
    fn entity(&mut self, e: &Entity) -> Fix {
        let d: &Drafting = self.d;
        let t = &d.tables;
        let h = e.handle;
        if invalid_geometry(&e.kind) {
            self.out.add(Defect::InvalidGeometry, h);
            return Fix::Erase;
        }
        match &e.kind {
            EntityKind::Insert(i) if !t.blocks.contains(i.block) => {
                self.out.add(Defect::MissingBlock, h);
                return Fix::Erase;
            }
            EntityKind::Image(i) if !t.image_defs.contains(i.definition) => {
                self.out.add(Defect::MissingImage, h);
                return Fix::Erase;
            }
            // A PDF underlay whose page is gone (mitcad#5219).
            EntityKind::PdfUnderlay(u) if !t.pdf_defs.contains(u.definition) => {
                self.out.add(Defect::MissingImage, h);
                return Fix::Erase;
            }
            _ => {}
        }
        let mut c = e.clone();
        let mut found: Vec<Defect> = Vec::new();
        if !t.layers.contains(c.common.layer) {
            found.push(Defect::MissingLayer);
            c.common.layer = self.fb.layer0;
        }
        if let LinetypeRef::Handle(lt) = c.common.linetype
            && !t.linetypes.contains(lt)
        {
            found.push(Defect::MissingLinetype);
            c.common.linetype = LinetypeRef::ByLayer;
        }
        let constraints = &d.constraints;
        if c.constrained_by.iter().any(|k| !constraints.contains(*k)) {
            found.push(Defect::MissingEntity);
            c.constrained_by.retain(|k| constraints.contains(*k));
        }
        // A multileader's block that does not exist: its content goes.
        if let EntityKind::MLeader(x) = &mut c.kind
            && matches!(&x.content, MLeaderContent::Block { block, .. } if !t.blocks.contains(*block))
        {
            found.push(Defect::MissingBlock);
            x.content = MLeaderContent::Nothing;
        }
        let mut text_styles: Vec<&mut Handle> = Vec::new();
        let mut dim_style: Option<&mut Handle> = None;
        let mut style: Option<(&mut Handle, Option<Handle>, bool)> = None;
        let exists = &self.exists;
        match &mut c.kind {
            EntityKind::Text(x) => text_styles.push(&mut x.style),
            EntityKind::MText(x) => text_styles.push(&mut x.style),
            EntityKind::AttDef(x) => text_styles.push(&mut x.text.style),
            EntityKind::Insert(x) => {
                text_styles.extend(x.attributes.iter_mut().map(|a| &mut a.style))
            }
            EntityKind::Dimension(x) => {
                if x.block.is_some_and(|b| !t.blocks.contains(b)) {
                    found.push(Defect::MissingBlock);
                    x.block = None;
                }
                dim_style = Some(&mut x.style);
            }
            EntityKind::ArcDimension(x) => {
                if x.dimension.block.is_some_and(|b| !t.blocks.contains(b)) {
                    found.push(Defect::MissingBlock);
                    x.dimension.block = None;
                }
                dim_style = Some(&mut x.dimension.style);
            }
            EntityKind::Leader(x) => {
                if x.annotation.is_some_and(|a| !exists.contains(&a)) {
                    found.push(Defect::MissingEntity);
                    x.annotation = None;
                }
                dim_style = Some(&mut x.style);
            }
            EntityKind::Tolerance(x) => dim_style = Some(&mut x.style),
            EntityKind::Hatch(x) => {
                let mut dropped = false;
                for l in &mut x.loops {
                    let before = l.sources.len();
                    l.sources.retain(|s| exists.contains(s));
                    dropped |= l.sources.len() != before;
                }
                if dropped {
                    found.push(Defect::MissingEntity);
                    if x.loops.iter().all(|l| l.sources.is_empty()) {
                        x.associative = false;
                    }
                }
            }
            EntityKind::MLine(x) => {
                let has = t.mline_styles.contains(x.style);
                style = Some((&mut x.style, self.fb.mline, has));
            }
            EntityKind::MLeader(x) => {
                if x.arrow.is_some_and(|b| !t.blocks.contains(b)) {
                    found.push(Defect::MissingBlock);
                    x.arrow = None;
                }
                if let MLeaderContent::Text { style, .. } = &mut x.content {
                    text_styles.push(style);
                }
                let has = t.mleader_styles.contains(x.style);
                style = Some((&mut x.style, self.fb.mleader, has));
            }
            EntityKind::Table(x) => {
                let mut missing = x.block.is_some_and(|b| !t.blocks.contains(b));
                if missing {
                    x.block = None;
                }
                for cell in &mut x.cells {
                    if cell.block.is_some_and(|b| !t.blocks.contains(b)) {
                        cell.block = None;
                        missing = true;
                    }
                }
                if missing {
                    found.push(Defect::MissingBlock);
                }
                let has = t.table_styles.contains(x.style);
                style = Some((&mut x.style, self.fb.table, has));
            }
            _ => {}
        }
        let mut missing_text = false;
        for s in text_styles {
            if !t.text_styles.contains(*s) {
                missing_text = true;
                *s = self.fb.text;
            }
        }
        if missing_text {
            self.fb.text_used = true;
            found.push(Defect::MissingTextStyle);
        }
        if let Some(s) = dim_style
            && !t.dim_styles.contains(*s)
        {
            *s = self.fb.dim();
            found.push(Defect::MissingDimStyle);
        }
        if let Some((s, fallback, has)) = style
            && !has
        {
            found.push(Defect::MissingStyle);
            match fallback {
                Some(f) => *s = f,
                None => {
                    self.out.left.insert(h);
                }
            }
        }
        if found.is_empty() {
            return Fix::Keep;
        }
        for defect in found {
            self.out.add(defect, h);
        }
        Fix::Replace(Box::new(c))
    }
}

/// Audits and fixes the drawing; says what it found.
fn audit_and_fix(d: &mut Drafting) -> Audited {
    let mut out = Audited::default();
    // The next handle first, so that what is made below takes new ones.
    let handles = d.handles();
    if handles.iter().any(|h| *h >= d.seed.peek()) {
        out.add(Defect::HandleSeed, Handle::NONE);
        for h in handles {
            d.seed.reserve(h);
        }
    }
    let broken = break_circles(d, &mut out);
    // The entities, the spaces' and the blocks'.
    let exists: HashSet<Handle> = iter::once(&d.model)
        .chain(d.papers.values())
        .chain(d.tables.blocks.iter().map(|b| &b.entities))
        .flat_map(|s| s.handles())
        .collect();
    let fb = Fallbacks::of(d);
    let mut scan = Scan {
        d: &*d,
        exists,
        fb,
        out,
    };
    let spaces: Vec<SpaceId> = iter::once(SpaceId::Model)
        .chain(d.papers.keys().cloned().map(SpaceId::Paper))
        .collect();
    let mut space_fixes: Vec<(SpaceId, Vec<Handle>, Vec<Entity>)> = Vec::new();
    for id in &spaces {
        let Some(store) = d.space(id) else { continue };
        let (erase, replace) = scan_store(&mut scan, store.iter().map(|e| e.as_ref()));
        if !erase.is_empty() || !replace.is_empty() {
            space_fixes.push((id.clone(), erase, replace));
        }
    }
    let mut block_fixes: Vec<(Handle, Vec<Handle>, Vec<Entity>)> = Vec::new();
    for b in d.tables.blocks.iter() {
        let (erase, replace) = scan_store(&mut scan, b.entities.iter().map(|e| e.as_ref()));
        if !erase.is_empty() || !replace.is_empty() {
            block_fixes.push((b.handle, erase, replace));
        }
    }
    let entry_fixes = scan_entries(&mut scan);
    let Scan {
        exists,
        mut fb,
        mut out,
        ..
    } = scan;
    // The current layer and styles.
    let t = &d.tables;
    let current_layer = !t.layers.contains(t.current_layer);
    let current_text = !t.text_styles.contains(t.current_text_style);
    let current_dim = !t.dim_styles.contains(t.current_dim_style);
    if current_layer || current_text || current_dim {
        out.add(Defect::MissingCurrent, Handle::NONE);
    }
    if current_text {
        fb.text_used = true;
    }
    if current_dim {
        fb.dim();
    }
    if fb.new_layer0 {
        out.add(Defect::MissingLayerZero, fb.layer0);
    }
    // The fixes.
    make_fallbacks(d, &fb);
    for (id, erase, replace) in space_fixes {
        if let Some(store) = d.space_mut(&id) {
            store.remove_many(&erase);
            for e in replace {
                store.replace(e);
            }
        }
    }
    let changed_blocks: BTreeSet<Handle> =
        block_fixes.iter().map(|(b, ..)| *b).chain(broken).collect();
    for (b, erase, replace) in block_fixes {
        if let Some(block) = d.tables_mut().blocks.get_mut(b) {
            block.entities.remove_many(&erase);
            for e in replace {
                block.entities.replace(e);
            }
        }
    }
    entry_fixes.apply(d, &fb, &exists);
    let t = d.tables_mut();
    if current_layer {
        t.current_layer = fb.layer0;
    }
    if current_text {
        t.current_text_style = fb.text;
    }
    if current_dim {
        t.current_dim_style = fb.dim;
    }
    // Constraints on entities that are no longer there.
    let lost: Vec<Handle> = d
        .constraints
        .iter()
        .filter(|c| {
            let space = d.space(&c.space());
            c.entities()
                .iter()
                .any(|e| !space.is_some_and(|s| s.contains(*e)))
        })
        .map(|c| c.handle)
        .collect();
    if !lost.is_empty() {
        for h in &lost {
            out.add(Defect::LostConstraint, *h);
        }
        constraint::remove(d, &lost);
    }
    for b in changed_blocks {
        if d.tables.blocks.contains(b) {
            d.block_changed(b);
        }
    }
    out
}

/// What a store's entities have: the handles to erase and the entities
/// fixed.
fn scan_store<'e>(
    scan: &mut Scan<'_>,
    entities: impl Iterator<Item = &'e Entity>,
) -> (Vec<Handle>, Vec<Entity>) {
    let mut erase = Vec::new();
    let mut replace = Vec::new();
    for e in entities {
        match scan.entity(e) {
            Fix::Keep => {}
            Fix::Erase => erase.push(e.handle),
            Fix::Replace(c) => replace.push(*c),
        }
    }
    (erase, replace)
}

/// Erases the block references that make a block hold itself: each
/// block in turn, against the blocks as the erasing has left them. The
/// blocks changed.
fn break_circles(d: &mut Drafting, out: &mut Audited) -> Vec<Handle> {
    let mut changed = Vec::new();
    let blocks: Vec<Handle> = d.tables.blocks.handles().collect();
    for b in blocks {
        let Some(def) = d.tables.blocks.get(b) else {
            continue;
        };
        let closing: Vec<Handle> = def
            .entities
            .iter()
            .filter(|e| match &e.kind {
                EntityKind::Insert(i) => holds(&d.tables, i.block, b),
                _ => false,
            })
            .map(|e| e.handle)
            .collect();
        if closing.is_empty() {
            continue;
        }
        out.add(Defect::SelfHoldingBlock, b);
        if let Some(def) = d.tables_mut().blocks.get_mut(b) {
            def.entities.remove_many(&closing);
        }
        changed.push(b);
    }
    changed
}

/// The table entries' defects to fix: by the entry's handle.
#[derive(Default)]
struct EntryFixes {
    layers: Vec<Handle>,
    dim_styles: Vec<Handle>,
    mleader_styles: Vec<Handle>,
    table_styles: Vec<Handle>,
    mline_styles: Vec<Handle>,
    linetypes: Vec<Handle>,
    groups: Vec<Handle>,
}

fn scan_entries(scan: &mut Scan<'_>) -> EntryFixes {
    let d: &Drafting = scan.d;
    let t = &d.tables;
    let mut fixes = EntryFixes::default();
    let text = |h: Handle| t.text_styles.contains(h);
    let block = |h: Option<Handle>| h.is_none_or(|b| t.blocks.contains(b));
    let linetype = |r: LinetypeRef| match r {
        LinetypeRef::Handle(h) => t.linetypes.contains(h),
        _ => true,
    };
    fixes.layers = t
        .layers
        .iter()
        .filter(|l| !t.linetypes.contains(l.linetype))
        .map(|l| l.handle)
        .collect();
    fixes.dim_styles = t
        .dim_styles
        .iter()
        .filter(|s| !text(s.text_style) || !block(s.arrow_block))
        .map(|s| s.handle)
        .collect();
    fixes.mleader_styles = t
        .mleader_styles
        .iter()
        .filter(|s| !s.text_style.is_none_or(text) || !block(s.arrow) || !block(s.block))
        .map(|s| s.handle)
        .collect();
    fixes.table_styles = t
        .table_styles
        .iter()
        .filter(|s| s.cells.iter().any(|c| !text(c.text_style)))
        .map(|s| s.handle)
        .collect();
    fixes.mline_styles = t
        .mline_styles
        .iter()
        .filter(|s| s.elements.iter().any(|el| !linetype(el.linetype)))
        .map(|s| s.handle)
        .collect();
    fixes.linetypes = t
        .linetypes
        .iter()
        .filter(|l| {
            l.elements
                .iter()
                .any(|el| !el.style.is_none() && !text(el.style))
        })
        .map(|l| l.handle)
        .collect();
    fixes.groups = t
        .groups
        .iter()
        .filter(|g| g.entities.iter().any(|h| !scan.exists.contains(h)))
        .map(|g| g.handle)
        .collect();
    let named = fixes
        .layers
        .iter()
        .chain(&fixes.dim_styles)
        .chain(&fixes.mleader_styles)
        .chain(&fixes.table_styles)
        .chain(&fixes.mline_styles)
        .chain(&fixes.linetypes);
    for h in named {
        scan.out.add(Defect::MissingEntryOfEntry, *h);
    }
    for h in &fixes.groups {
        scan.out.add(Defect::MissingEntity, *h);
    }
    if !fixes.dim_styles.is_empty()
        || !fixes.mleader_styles.is_empty()
        || !fixes.table_styles.is_empty()
        || !fixes.linetypes.is_empty()
    {
        scan.fb.text_used = true;
    }
    fixes
}

impl EntryFixes {
    fn apply(self, d: &mut Drafting, fb: &Fallbacks, exists: &HashSet<Handle>) {
        let continuous = if self.layers.is_empty() {
            Handle::NONE
        } else {
            continuous(d)
        };
        let t = d.tables_mut();
        let blocks: BTreeSet<Handle> = t.blocks.handles().collect();
        let texts: BTreeSet<Handle> = t.text_styles.handles().collect();
        let linetypes: BTreeSet<Handle> = t.linetypes.handles().collect();
        let block = |b: &mut Option<Handle>| {
            if b.is_some_and(|h| !blocks.contains(&h)) {
                *b = None;
            }
        };
        let text = |s: &mut Handle| {
            if !texts.contains(&*s) {
                *s = fb.text;
            }
        };
        for h in self.layers {
            if let Some(l) = t.layers.get_mut(h) {
                l.linetype = continuous;
            }
        }
        for h in self.dim_styles {
            if let Some(s) = t.dim_styles.get_mut(h) {
                text(&mut s.text_style);
                block(&mut s.arrow_block);
            }
        }
        for h in self.mleader_styles {
            if let Some(s) = t.mleader_styles.get_mut(h) {
                if let Some(style) = &mut s.text_style {
                    text(style);
                }
                block(&mut s.arrow);
                block(&mut s.block);
            }
        }
        for h in self.table_styles {
            if let Some(s) = t.table_styles.get_mut(h) {
                for c in &mut s.cells {
                    text(&mut c.text_style);
                }
            }
        }
        for h in self.mline_styles {
            if let Some(s) = t.mline_styles.get_mut(h) {
                for el in &mut s.elements {
                    if let LinetypeRef::Handle(lt) = el.linetype
                        && !linetypes.contains(&lt)
                    {
                        el.linetype = LinetypeRef::ByLayer;
                    }
                }
            }
        }
        for h in self.linetypes {
            if let Some(l) = t.linetypes.get_mut(h) {
                for el in &mut l.elements {
                    if !el.style.is_none() {
                        text(&mut el.style);
                    }
                }
            }
        }
        for h in self.groups {
            if let Some(g) = t.groups.get_mut(h) {
                g.entities.retain(|e| exists.contains(e));
            }
        }
    }
}

/// The line type `Continuous`, loaded when the drawing lacks it.
fn continuous(d: &mut Drafting) -> Handle {
    let measurement = d.header.measurement;
    Arc::make_mut(&mut d.tables)
        .load_linetype(&mut d.seed, "Continuous", measurement)
        .unwrap_or(Handle::NONE)
}

/// Makes the fallbacks the fixes point at that the drawing lacks: layer
/// 0, and the `Standard` text and dimension styles when used.
fn make_fallbacks(d: &mut Drafting, fb: &Fallbacks) {
    if fb.new_layer0 {
        let linetype = continuous(d);
        d.tables_mut().layers.insert(Layer {
            handle: fb.layer0,
            name: "0".to_string(),
            color: Color::Index(7),
            linetype,
            lineweight: Lineweight::Default,
            alpha: None,
            off: false,
            frozen: false,
            locked: false,
            plot: true,
            description: String::new(),
            plot_style: Handle::NONE,
            attached: Attached::default(),
        });
        d.seed.reserve(fb.layer0);
    }
    if fb.new_text && fb.text_used {
        d.tables_mut().text_styles.insert(TextStyle {
            handle: fb.text,
            name: "Standard".to_string(),
            font: String::new(),
            big_font: String::new(),
            height: 0.0,
            width_factor: 1.0,
            oblique: 0.0,
            flags: 0,
            attached: Attached::default(),
        });
        d.seed.reserve(fb.text);
    }
    if fb.new_dim && fb.dim_used {
        d.tables_mut()
            .dim_styles
            .insert(DimStyle::iso(fb.dim, "Standard", fb.text));
        d.seed.reserve(fb.dim);
    }
}

#[cfg(test)]
#[path = "audit/tests.rs"]
mod tests;
