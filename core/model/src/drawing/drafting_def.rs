// SPDX-License-Identifier: MIT
//! 2D drafting in a drawing (mitcad#4734, the line mitcad#4729): each
//! drawing holds a drafting drawing of its own (`mitcad_drafting`), its
//! model space and the paper space of each of its sheets, with the tables
//! they share; a sheet view can show a window of the model space at a scale
//! (a model space viewport, [`super::def::Subject::ModelSpace`]).
//!
//! - **The model space** is drawn at real size in the drawing's millimetres.
//!   A drawing needs no view of the 3D model to have one: a pure 2D drawing
//!   is a drawing of the root component whose sheets show only viewports.
//! - **A sheet's paper space** holds what is drawn on the sheet itself, in
//!   sheet millimetres. The lines, arcs, texts and hatches sheets kept
//!   before (`DrawingSheet.sketch`, mitcad#729) are moved into it when a
//!   drawing is read or given ([`Drawing::upgrade_drafting`]), each with its
//!   number as its handle, so that the commands that draw, edit, move and
//!   delete them by number, and the sheet's look, stay as they were: they
//!   reach the paper space through [`Drawing::sheet_sketch`] and its
//!   siblings. Paper space entities of other kinds are drawn by the
//!   drafting renderer (mitcad#4737).
//! - **Numbers and handles** share one range in a drawing: a new
//!   annotation number is past every handle the drafting gave out
//!   ([`Drawing::next_annotation_id`]), and a new handle past every
//!   annotation number ([`Drawing::next_drafting_handle`]), so that a
//!   paper space item's handle is its number.
//! - **Shared and compared by pointer** (the rule of the line: nothing per
//!   command walks every entity): the drafting is held behind an `Arc`, and
//!   its stores compare by chunk tokens.
//! - **Saved** as `SavedDrafting`: in a design of one file with the
//!   entities in it, in a project's design by chunk files in the project's
//!   `.mitcad/drafting` ([`DrawingDrafting::with_chunks_in`], read back by
//!   [`DrawingDrafting::read_chunks`]); version control adds those files
//!   with the design (`drafting_references`).

use std::collections::HashSet;
use std::f64::consts::TAU;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use mitcad_drafting::entity::{
    Arc as ArcEntity, Common, Entity, EntityKind, Hatch, ISO_128_LINEWEIGHTS, Line, LinetypeRef,
    Lineweight, PatternLine, Text,
};
use mitcad_drafting::layers::resolve;
use mitcad_drafting::outline::Outline;
use mitcad_drafting::render::faded_on_screen;
use mitcad_drafting::save::{ChunkStore, FileError, SaveCache, SavedDrafting};
use mitcad_drafting::{
    Attached, Drafting, DrawingUnits, Handle, RawGroup, Rect, SpaceId, Store, Tables, Turn, XData,
};
use mitcad_model_base::Sha256;

use super::annotate_def::{DRAWN_HATCH_SPACING, PenPattern, PenWidth, SketchItem, SketchPen};
use super::def::{Drawing, Subject};
use super::hatch_def::HatchAngle;
use super::model_space_look::ModelSpaceLook;
use super::shared::Shared;
use super::text_style::TextStyle;
use super::{P2, ViewCurve, ViewEdge, ViewEdgeKind, ViewProjection};
use crate::sketch::geometry::Curve2;

/// Why an edit of a drawing's drafting is refused while its chunk files
/// could not be read: what to do about it, the opening's warning having
/// said which drawing and why (mitcad#5929).
pub const UNREAD: &str = "this drawing's 2D drafting could not be read when the design was \
     opened, so it cannot be changed: open the design from its project's folder with the \
     project's files in place, or open a saved version of the design from Version History";

/// The pattern name of a sheet's hatch kept in its paper space: a
/// user-defined pattern of parallel lines (DXF's own name for one).
pub const SHEET_HATCH_PATTERN: &str = "_USER";

/// MitCad's extended data on a sheet's item in its paper space
/// (mitcad#5618): a rectangle's tie and a text's style, which a drafting
/// entity has no field for (`mitcad_drafting::raw::SHEET_ITEM_APP`). Kept
/// by the drawing's saved form and by its DXF and DWG, as any
/// application's.
pub use mitcad_drafting::raw::SHEET_ITEM_APP;

/// How far a model space viewport's curves may stray from the true curves
/// on the sheet, paper millimetres.
const VIEWPORT_DEVIATION: f64 = 0.02;

/// A drawing's 2D drafting: none, its spaces in memory, or (read from a
/// project's design whose chunk files have not been read) its saved form.
#[derive(Clone, Default)]
pub struct DrawingDrafting {
    spaces: Option<Arc<Drafting>>,
    /// Its saved form naming chunk files: while they are not read (no
    /// spaces), and on the copy a project's save writes.
    referring: Option<Arc<SavedDrafting>>,
    /// The chunk files the last project save wrote (shared by the copies of
    /// the drawing), so that the next one encodes only the chunks edited
    /// since.
    cache: Arc<Mutex<SaveCache>>,
}

fn lock(cache: &Mutex<SaveCache>) -> MutexGuard<'_, SaveCache> {
    match cache.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

impl DrawingDrafting {
    /// A drawing's drafting in memory.
    pub fn of(drafting: Drafting) -> Self {
        Self {
            spaces: Some(Arc::new(drafting)),
            ..Self::default()
        }
    }

    /// Whether the drawing has no drafting (nothing is saved for it).
    pub fn is_empty(&self) -> bool {
        self.spaces.is_none() && self.referring.is_none()
    }

    /// Its spaces, when it has them and they are read.
    pub fn get(&self) -> Option<&Drafting> {
        self.spaces.as_deref()
    }

    /// Whether it names chunk files not read yet (a project's design read
    /// without its store, or a file missing from it).
    pub fn is_unread(&self) -> bool {
        self.spaces.is_none() && self.referring.is_some()
    }

    /// Whether the two hold the same drafting, held by both, not compared.
    pub fn ptr_eq(a: &Self, b: &Self) -> bool {
        match (&a.spaces, &b.spaces) {
            (Some(x), Some(y)) => Arc::ptr_eq(x, y),
            (None, None) => match (&a.referring, &b.referring) {
                (Some(x), Some(y)) => Arc::ptr_eq(x, y),
                (None, None) => true,
                _ => false,
            },
            _ => false,
        }
    }

    /// The drafting to edit, copied first when an undo step holds it too;
    /// made, its handles from `next`, when the drawing has none. Refused
    /// while its chunk files are not read.
    pub fn make_mut(&mut self, next: Handle) -> Result<&mut Drafting, String> {
        if self.is_unread() {
            return Err(UNREAD.to_owned());
        }
        self.referring = None;
        let spaces = self
            .spaces
            .get_or_insert_with(|| Arc::new(Drafting::starting_at(next)));
        Ok(Arc::make_mut(spaces))
    }

    /// The drawing's unit and formats (mitcad#4900), read or not: a
    /// drawing without drafting's are millimetres.
    pub fn units(&self) -> DrawingUnits {
        match (self.get(), self.referring()) {
            (Some(d), _) => *d.units(),
            (None, Some(saved)) => saved.header.units,
            (None, None) => DrawingUnits::default(),
        }
    }

    /// Its saved form naming chunk files, when it has one.
    pub fn referring(&self) -> Option<&SavedDrafting> {
        self.referring.as_deref()
    }

    /// The chunk files its saved form names, each once.
    pub fn references(&self) -> Vec<Sha256> {
        self.referring
            .as_ref()
            .map(|r| r.references())
            .unwrap_or_default()
    }

    /// Reads the chunk files its saved form names from `store` (a
    /// project's `.mitcad/drafting`), each checked; the cache then knows
    /// them, so that the next save writes nothing for them.
    pub fn read_chunks(&mut self, store: &dyn ChunkStore) -> Result<(), FileError> {
        if self.spaces.is_some() {
            return Ok(());
        }
        let Some(saved) = self.referring.clone() else {
            return Ok(());
        };
        let mut cache = SaveCache::new();
        let drafting = mitcad_drafting::save::load(&saved, Some(store), Some(&mut cache))?;
        *lock(&self.cache) = cache;
        self.spaces = Some(Arc::new(drafting));
        self.referring = None;
        Ok(())
    }

    /// A copy whose saved form names chunk files, those not in `store`
    /// written into it (a project's save): only the chunks whose tokens
    /// the last save did not see are encoded again.
    pub fn with_chunks_in(&self, store: &dyn ChunkStore) -> Result<DrawingDrafting, FileError> {
        let Some(spaces) = &self.spaces else {
            return Ok(self.clone());
        };
        let saved = {
            let mut cache = lock(&self.cache);
            mitcad_drafting::save::save(spaces, store, &mut cache)?.0
        };
        Ok(DrawingDrafting {
            spaces: Some(Arc::clone(spaces)),
            referring: Some(Arc::new(saved)),
            cache: Arc::clone(&self.cache),
        })
    }
}

impl PartialEq for DrawingDrafting {
    fn eq(&self, other: &Self) -> bool {
        match (&self.spaces, &other.spaces) {
            // The stores compare by their chunks' tokens first.
            (Some(a), Some(b)) => Arc::ptr_eq(a, b) || **a == **b,
            (None, None) => match (&self.referring, &other.referring) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b) || **a == **b,
                (None, None) => true,
                _ => false,
            },
            _ => false,
        }
    }
}

impl fmt::Debug for DrawingDrafting {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (&self.spaces, &self.referring) {
            (Some(d), _) => write!(f, "DrawingDrafting({} entities)", d.entity_count()),
            (None, Some(_)) => write!(f, "DrawingDrafting(not read)"),
            (None, None) => write!(f, "DrawingDrafting(none)"),
        }
    }
}

impl Serialize for DrawingDrafting {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match (&self.referring, &self.spaces) {
            (Some(saved), _) => saved.serialize(serializer),
            (None, Some(spaces)) => {
                mitcad_drafting::save::save_inline(spaces).serialize(serializer)
            }
            (None, None) => serializer.serialize_none(),
        }
    }
}

impl<'de> Deserialize<'de> for DrawingDrafting {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let Some(saved) = Option::<SavedDrafting>::deserialize(deserializer)? else {
            return Ok(Self::default());
        };
        if saved.is_inline() {
            let drafting = mitcad_drafting::save::load(&saved, None, None)
                .map_err(serde::de::Error::custom)?;
            return Ok(Self::of(drafting));
        }
        Ok(Self {
            referring: Some(Arc::new(saved)),
            ..Self::default()
        })
    }
}

// --- A sheet's items in its paper space -------------------------------------

/// The ISO 128 line weight of a pen's width.
fn pen_weight(width: PenWidth) -> Lineweight {
    let i = match width {
        PenWidth::Thin => 0,
        PenWidth::Thick => 1,
        PenWidth::ExtraThick => 2,
    };
    Lineweight::Hundredths(ISO_128_LINEWEIGHTS[i])
}

/// The pen width of a line weight: the nearest of ISO 128's three, thin
/// when by layer or the drawing's default.
fn weight_pen(weight: Lineweight) -> PenWidth {
    match weight {
        Lineweight::Hundredths(w) if w >= ISO_128_LINEWEIGHTS[2] => PenWidth::ExtraThick,
        Lineweight::Hundredths(w) if w >= ISO_128_LINEWEIGHTS[1] => PenWidth::Thick,
        _ => PenWidth::Thin,
    }
}

/// The line type a new drawing's tables give a pattern (`Tables::new`;
/// standard names since mitcad#4900).
fn pattern_linetype(pattern: PenPattern) -> &'static str {
    match pattern {
        PenPattern::Continuous => "Continuous",
        PenPattern::Dashed => "DASHED",
        PenPattern::Chain => "CENTER",
        PenPattern::Phantom => "PHANTOM",
        // A drawing sketch's patterns (mitcad#5811).
        PenPattern::Dotted => "DOT",
        PenPattern::DashDotted => "DASHDOT",
    }
}

fn linetype_pattern(tables: &Tables, linetype: LinetypeRef) -> PenPattern {
    let LinetypeRef::Handle(h) = linetype else {
        return PenPattern::Continuous;
    };
    let Some(entry) = tables.linetypes.get(h) else {
        return PenPattern::Continuous;
    };
    // The standard line types of both sets (mitcad#4900) and the name a
    // file of an older MitCad may still have.
    match entry.name.to_uppercase().as_str() {
        "DASHED" | "HIDDEN" | "ACAD_ISO02W100" | "ACAD_ISO03W100" => PenPattern::Dashed,
        "CENTER" | "CHAIN" | "DASHDOT" | "ACAD_ISO04W100" | "ACAD_ISO10W100" => PenPattern::Chain,
        "PHANTOM" | "DIVIDE" | "ACAD_ISO05W100" => PenPattern::Phantom,
        _ => PenPattern::Continuous,
    }
}

/// An entity's properties with a line's or an arc's pen.
fn with_pen(mut common: Common, tables: &Tables, pen: SketchPen) -> Common {
    common.lineweight = pen_weight(pen.width);
    common.linetype = tables
        .linetypes
        .by_name(pattern_linetype(pen.pattern))
        .map_or(LinetypeRef::ByLayer, |l| LinetypeRef::Handle(l.handle));
    common
}

/// The entity of a sheet's item: a line, an arc, a single-line text (its
/// line breaks kept in its value) or a hatch around its point, with the
/// handle `handle`. `common` is the entity's properties before (its layer,
/// colour), or the current layer's for a new one. What a line's or an
/// arc's points referred to is not kept: on a sheet they refer to nothing.
pub fn sketch_entity(
    item: &SketchItem,
    handle: Handle,
    tables: &Tables,
    common: Option<&Common>,
) -> Entity {
    let common = common
        .cloned()
        .unwrap_or_else(|| Common::on(tables.current_layer));
    let (common, kind) = match item {
        SketchItem::Line { from, to, pen, .. } => (
            with_pen(common, tables, *pen),
            EntityKind::Line(Line {
                start: *from,
                end: *to,
            }),
        ),
        SketchItem::Arc {
            center,
            radius,
            start,
            end,
            pen,
            ..
        } => (
            with_pen(common, tables, *pen),
            EntityKind::Arc(ArcEntity {
                center: *center,
                radius: *radius,
                start_angle: *start,
                end_angle: *end,
            }),
        ),
        SketchItem::Text {
            text, at, height, ..
        } => (
            common,
            EntityKind::Text(Text {
                at: *at,
                align_at: None,
                // No height of its own: the drawing's.
                height: height.unwrap_or(0.0),
                text: text.clone(),
                rotation: 0.0,
                width_factor: 1.0,
                oblique: 0.0,
                style: tables.current_text_style,
                halign: 0,
                valign: 0,
                flags: 0,
            }),
        ),
        SketchItem::Hatch {
            at, angle, spacing, ..
        } => {
            let turn = angle.degrees().to_radians();
            (
                common,
                EntityKind::Hatch(Hatch {
                    pattern: SHEET_HATCH_PATTERN.to_owned(),
                    solid: false,
                    // Its area is found again around its point on every
                    // draw.
                    associative: true,
                    style: 0,
                    pattern_type: 0,
                    angle: turn,
                    scale: 1.0,
                    double: false,
                    loops: Vec::new(),
                    pattern_lines: vec![PatternLine {
                        angle: turn,
                        base: [0.0, 0.0],
                        offset: [-turn.sin() * spacing, turn.cos() * spacing],
                        dashes: Vec::new(),
                    }],
                    seeds: vec![*at],
                    gradient: None,
                }),
            )
        }
    };
    let mut common = common;
    set_sheet_item_xdata(&mut common.attached, item);
    Entity::new(handle, common, kind)
}

/// The item's own extended data ([`SHEET_ITEM_APP`]) in place of what the
/// entity carried before: a rectangle's side its tie, a text its style;
/// none for the rest.
fn set_sheet_item_xdata(attached: &mut Attached, item: &SketchItem) {
    attached
        .xdata
        .retain(|x| !x.app.eq_ignore_ascii_case(SHEET_ITEM_APP));
    let groups = match item {
        SketchItem::Line {
            rectangle: Some(of),
            ..
        } => vec![
            RawGroup::new(1000, "rectangle"),
            RawGroup::new(1071, of.to_string()),
        ],
        SketchItem::Text { style, .. } => [
            (style.bold, "bold"),
            (style.italic, "italic"),
            (style.underline, "underline"),
        ]
        .into_iter()
        .filter(|(on, _)| *on)
        .map(|(_, word)| RawGroup::new(1000, word))
        .collect(),
        _ => Vec::new(),
    };
    if !groups.is_empty() {
        attached.xdata.push(XData {
            app: SHEET_ITEM_APP.to_owned(),
            groups,
        });
    }
}

/// The rectangle a paper space line is a side of, by its extended data.
fn rectangle_of(attached: &Attached) -> Option<u32> {
    u32::try_from(attached.sheet_rectangle()?).ok()
}

/// A paper space text's style, by its extended data; Normal without.
fn text_style_of(attached: &Attached) -> TextStyle {
    let mut style = TextStyle::NORMAL;
    let Some(x) = attached.xdata_of(SHEET_ITEM_APP) else {
        return style;
    };
    for g in x.groups.iter().filter(|g| g.code() == 1000) {
        let word = g.value().trim();
        if word.eq_ignore_ascii_case("bold") {
            style.bold = true;
        } else if word.eq_ignore_ascii_case("italic") {
            style.italic = true;
        } else if word.eq_ignore_ascii_case("underline") {
            style.underline = true;
        }
    }
    style
}

/// A paper space entity as a sheet's item, numbered by its handle: a line,
/// an arc, a circle (an arc of a whole turn), a plain text and a hatch
/// around a point; None for the other kinds and forms, which the drafting
/// renderer draws (mitcad#4737), and for a handle past a number's range.
pub fn sketch_item_of(entity: &Entity, tables: &Tables) -> Option<SketchItem> {
    let id = u32::try_from(entity.handle.0).ok()?;
    // Its line type and weight as drawn: by layer through its layer
    // (mitcad#4743).
    let pen = || {
        let drawn = resolve(&entity.common, tables, None);
        SketchPen {
            width: weight_pen(drawn.lineweight),
            pattern: linetype_pattern(tables, LinetypeRef::Handle(drawn.linetype)),
        }
    };
    match &entity.kind {
        // A rectangle's side and a text's style by MitCad's extended data
        // (mitcad#5618).
        EntityKind::Line(l) => Some(SketchItem::Line {
            id,
            from: l.start,
            to: l.end,
            pen: pen(),
            refs: Vec::new(),
            rectangle: rectangle_of(&entity.common.attached),
        }),
        EntityKind::Arc(a) => Some(SketchItem::Arc {
            id,
            center: a.center,
            radius: a.radius,
            start: a.start_angle,
            end: a.end_angle,
            pen: pen(),
            refs: Vec::new(),
        }),
        EntityKind::Circle(c) => Some(SketchItem::Arc {
            id,
            center: c.center,
            radius: c.radius,
            start: 0.0,
            end: TAU,
            pen: pen(),
            refs: Vec::new(),
        }),
        EntityKind::Text(t)
            if t.rotation == 0.0
                && t.halign == 0
                && t.valign == 0
                && t.width_factor == 1.0
                && t.oblique == 0.0
                && t.flags == 0 =>
        {
            Some(SketchItem::Text {
                id,
                text: t.text.clone(),
                at: t.at,
                height: (t.height > 0.0).then_some(t.height),
                style: text_style_of(&entity.common.attached),
            })
        }
        EntityKind::Hatch(h)
            if h.pattern == SHEET_HATCH_PATTERN && h.loops.is_empty() && h.seeds.len() == 1 =>
        {
            let angle = HatchAngle::of_degrees(h.angle.to_degrees().round())?;
            let spacing = h
                .pattern_lines
                .first()
                .map(|l| l.offset[0].hypot(l.offset[1]))
                .filter(|s| s.is_finite() && *s > 0.0)
                .unwrap_or(DRAWN_HATCH_SPACING);
            Some(SketchItem::Hatch {
                id,
                at: h.seeds[0],
                angle,
                spacing,
            })
        }
        _ => None,
    }
}

/// The item with another number.
fn renumbered(mut item: SketchItem, new: u32) -> SketchItem {
    match &mut item {
        SketchItem::Line { id, .. }
        | SketchItem::Arc { id, .. }
        | SketchItem::Text { id, .. }
        | SketchItem::Hatch { id, .. } => *id = new,
    }
    item
}

impl Drawing {
    /// The first handle past every annotation number of the drawing.
    fn past_annotations(&self) -> Handle {
        Handle(u64::from(self.annotation_ids().max().unwrap_or(0)) + 1)
    }

    /// The handle its drafting gives out next (1 without drafting).
    pub(crate) fn next_handle_value(&self) -> u32 {
        self.drafting
            .get()
            .map_or(1, |d| u32::try_from(d.seed.peek().0).unwrap_or(u32::MAX))
    }

    /// Its drafting to edit, made when it has none (its handles past every
    /// annotation number); refused while its chunk files are not read.
    pub fn drafting_mut(&mut self) -> Result<&mut Drafting, String> {
        let next = self.past_annotations();
        self.drafting.make_mut(next)
    }

    /// Its drafting to edit, made in these units when it has none
    /// (mitcad#4900): a new drawing's line types come from its unit's set,
    /// the imperial one for inches and feet. Refused while its chunk files
    /// are not read.
    pub fn drafting_mut_in(&mut self, units: DrawingUnits) -> Result<&mut Drafting, String> {
        if self.drafting.is_empty() {
            let next = self.past_annotations();
            self.drafting = DrawingDrafting::of(Drafting::new_in(units, next));
        }
        self.drafting_mut()
    }

    /// Its drafting to edit by commands that give handles themselves (the
    /// command line's, mitcad#4735): made when it has none, its next
    /// handle past every annotation number, so that a paper space item's
    /// handle can be its number.
    pub fn drafting_for_commands(&mut self) -> Result<&mut Drafting, String> {
        let past = self.past_annotations();
        let drafting = self.drafting_mut()?;
        drafting.seed.reserve(Handle(past.0.saturating_sub(1)));
        Ok(drafting)
    }

    /// A new handle of its drafting, past every annotation number, so that
    /// a paper space item's handle can be its number.
    pub fn next_drafting_handle(&mut self) -> Result<Handle, String> {
        let past = self.past_annotations();
        let drafting = self.drafting_mut()?;
        drafting.seed.reserve(Handle(past.0.saturating_sub(1)));
        Ok(drafting.next_handle())
    }

    /// Which space of the drawing a command names: a sheet's paper space
    /// (`sheet`, from 0) or the model space.
    pub fn space_id(&self, sheet: Option<usize>) -> Result<SpaceId, String> {
        match sheet {
            None => Ok(SpaceId::Model),
            Some(si) => {
                let Some(s) = self.sheets.get(si) else {
                    return Err(format!("{} has no sheet {si}", self.name));
                };
                Ok(SpaceId::Paper(s.paper.clone().unwrap_or_default()))
            }
        }
    }

    /// The key of a sheet's paper space, given to the sheet when it has
    /// none: `P1`, `P2`, …, one no other sheet or space of the drawing has.
    pub fn paper_key(&mut self, si: usize) -> String {
        if let Some(key) = &self.sheets[si].paper {
            return key.clone();
        }
        let mut used: Vec<String> = self.sheets.iter().filter_map(|s| s.paper.clone()).collect();
        if let Some(d) = self.drafting.get() {
            used.extend(d.papers.keys().cloned());
        }
        let key = (1..)
            .map(|n| format!("P{n}"))
            .find(|k| !used.contains(k))
            .expect("the numbers go on");
        self.sheets[si].paper = Some(key.clone());
        key
    }

    /// A sheet's paper space, when it has one.
    pub fn paper(&self, si: usize) -> Option<&Store<Entity>> {
        let key = self.sheets.get(si)?.paper.as_ref()?;
        self.drafting.get()?.papers.get(key)
    }

    /// A store of the drawing by the space a command names: the model space
    /// or a sheet's paper space (empty, and made, when it has none yet).
    pub fn space_mut(&mut self, sheet: Option<usize>) -> Result<&mut Store<Entity>, String> {
        match sheet {
            None => Ok(&mut self.drafting_mut()?.model),
            Some(si) => {
                if si >= self.sheets.len() {
                    return Err(format!("{} has no sheet {si}", self.name));
                }
                let key = self.paper_key(si);
                Ok(self.drafting_mut()?.papers.entry(key).or_default())
            }
        }
    }

    /// A store of the drawing by the space a command names, when it has
    /// one.
    pub fn space(&self, sheet: Option<usize>) -> Option<&Store<Entity>> {
        match sheet {
            None => self.drafting.get().map(|d| &d.model),
            Some(si) => self.paper(si),
        }
    }

    /// A sheet's own lines, arcs, texts and hatches (mitcad#729), as its
    /// paper space keeps them, in draw order.
    pub fn sheet_sketch(&self, si: usize) -> Vec<SketchItem> {
        let (Some(paper), Some(d)) = (self.paper(si), self.drafting.get()) else {
            return Vec::new();
        };
        paper
            .iter()
            .filter_map(|e| sketch_item_of(e, &d.tables))
            .collect()
    }

    /// The numbers of what the screen draws faded on a sheet
    /// (mitcad#6137): what its paper space has on a locked layer and, while
    /// a block or an external reference is edited in place there,
    /// everything beside it. Plots and exports draw it as it is.
    pub fn sheet_sketch_faded(&self, si: usize) -> HashSet<u32> {
        let (Some(paper), Some(d)) = (self.paper(si), self.drafting.get()) else {
            return HashSet::new();
        };
        let space = SpaceId::Paper(self.sheets[si].paper.clone().unwrap_or_default());
        // Mostly nothing is: no entity looked at.
        let edited = d.tables.block_edit.as_ref();
        if !edited.is_some_and(|e| e.space() == space) && !d.tables.layers.iter().any(|l| l.locked)
        {
            return HashSet::new();
        }
        paper
            .iter()
            .filter(|e| faded_on_screen(&d.tables, &space, e))
            .filter_map(|e| u32::try_from(e.handle.0).ok())
            .collect()
    }

    /// The sheet's own item of this number, if it has one.
    pub fn sheet_sketch_item(&self, si: usize, id: u32) -> Option<SketchItem> {
        let d = self.drafting.get()?;
        let entity = self.paper(si)?.get(Handle(u64::from(id)))?;
        sketch_item_of(entity, &d.tables)
    }

    /// The sheet with its own item of this number, if any.
    pub fn sheet_of_sketch_item(&self, id: u32) -> Option<usize> {
        (0..self.sheets.len()).find(|&si| self.sheet_sketch_item(si, id).is_some())
    }

    /// Draws items on a sheet, on top, each with its number as its handle
    /// (an item whose number a handle of the drawing has takes a new one).
    /// Their numbers, as kept.
    pub fn push_sheet_sketch(
        &mut self,
        si: usize,
        items: impl IntoIterator<Item = SketchItem>,
    ) -> Result<Vec<u32>, String> {
        let items: Vec<SketchItem> = items.into_iter().collect();
        let key = self.paper_key(si);
        // Its handles past every number, the items' own too, worked out
        // once: a drafting made here gives its tables' entries handles
        // after the items' numbers, so that the items keep them (their
        // numbers were given before the drafting was there,
        // [`Drawing::next_annotation_id`]).
        let past_items = items
            .iter()
            .map(|item| u64::from(item.id()).saturating_add(1))
            .max()
            .unwrap_or(0);
        let next = Handle(self.past_annotations().0.max(past_items));
        self.drafting.make_mut(next)?;
        let mut ids = Vec::with_capacity(items.len());
        // Numbers given anew: a rectangle's sides (mitcad#5357) tied to its
        // first side's new number (mitcad#5618).
        let mut renumbers: Vec<(u32, u32)> = Vec::new();
        for mut item in items {
            if let Some(of) = item.rectangle()
                && let Some(&(_, new)) = renumbers.iter().find(|(old, _)| *old == of)
            {
                item.set_rectangle(Some(new));
            }
            let wanted = Handle(u64::from(item.id()));
            // A number at or past the drafting's next handle is free; one
            // below it (an item of a file written before, kept in an undo
            // step) only when no entity and no table entry has it.
            let taken = self.drafting.get().is_some_and(|d| {
                wanted.is_none()
                    || (wanted < d.seed.peek()
                        && (d.model.contains(wanted)
                            || d.papers.values().any(|p| p.contains(wanted))
                            || d.tables.handles().contains(&wanted)))
            });
            let drafting = self.drafting.make_mut(next)?;
            let (item, handle) = if taken {
                drafting.seed.reserve(Handle(next.0.saturating_sub(1)));
                let handle = drafting.next_handle();
                let id = u32::try_from(handle.0)
                    .map_err(|_| "the drawing has run out of numbers".to_owned())?;
                let old = item.id();
                renumbers.push((old, id));
                let mut item = renumbered(item, id);
                if item.rectangle() == Some(old) {
                    item.set_rectangle(Some(id));
                }
                (item, handle)
            } else {
                (item, wanted)
            };
            let entity = sketch_entity(&item, handle, &drafting.tables, None);
            drafting.seed.reserve(handle);
            drafting.papers.entry(key.clone()).or_default().push(entity);
            ids.push(item.id());
        }
        Ok(ids)
    }

    /// Replaces a sheet's item by its number, keeping its place in the draw
    /// order, its layer and its colour; whether the sheet had it.
    pub fn replace_sheet_sketch(&mut self, si: usize, item: &SketchItem) -> Result<bool, String> {
        let handle = Handle(u64::from(item.id()));
        let Some(old) = self.paper(si).and_then(|p| p.get(handle)).cloned() else {
            return Ok(false);
        };
        let key = self.paper_key(si);
        let drafting = self.drafting_mut()?;
        let entity = sketch_entity(item, handle, &drafting.tables, Some(&old.common));
        Ok(drafting
            .papers
            .get_mut(&key)
            .is_some_and(|p| p.replace(entity)))
    }

    /// Takes a sheet's items of these numbers away; how many it had.
    pub fn remove_sheet_sketch(&mut self, si: usize, ids: &[u32]) -> Result<usize, String> {
        let handles: Vec<Handle> = ids.iter().map(|id| Handle(u64::from(*id))).collect();
        let Some(paper) = self.paper(si) else {
            return Ok(0);
        };
        if !handles.iter().any(|h| paper.contains(*h)) {
            return Ok(0);
        }
        let key = self.paper_key(si);
        let drafting = self.drafting_mut()?;
        Ok(drafting
            .papers
            .get_mut(&key)
            .map_or(0, |p| p.remove_many(&handles).len()))
    }

    /// Empties a sheet's paper space.
    pub fn clear_sheet_sketch(&mut self, si: usize) -> Result<(), String> {
        if self.paper(si).is_none_or(Store::is_empty) {
            return Ok(());
        }
        let key = self.paper_key(si);
        self.drafting_mut()?.papers.remove(&key);
        Ok(())
    }

    /// Brings a drawing read or given in an older form up to date
    /// (mitcad#4734): the lines, arcs, texts and hatches its sheets kept
    /// themselves go into their paper spaces, each with its number as its
    /// handle; a model space viewport's own scale goes into its subject;
    /// the paper spaces of sheets that are gone are dropped; a model space
    /// view without a number gets one (mitcad#6105). What each sheet shows of
    /// the other sheets' views is worked out too (mitcad#6961,
    /// [`Drawing::link_sheets`]), and the views at their sheet's scale take
    /// it (mitcad#6965). Nothing is copied when nothing is to change.
    pub fn upgrade_drafting(&mut self) -> Result<(), String> {
        self.number_model_space_views();
        self.link_sheets();
        // Items a sheet may not keep stay where they are, so that the
        // drawing's check refuses them as before.
        let movable = self
            .sheets
            .iter()
            .flat_map(|s| &s.legacy_sketch)
            .all(|item| super::def::check_sheet_item(item).is_ok());
        if movable && self.sheets.iter().any(|s| !s.legacy_sketch.is_empty()) {
            // Made before any item is taken out, so that its tables'
            // handles come after every number.
            let next = self.past_annotations();
            self.drafting.make_mut(next)?;
            for si in 0..self.sheets.len() {
                // A sheet without such items is read, not copied: the
                // sheets are shared (mitcad#4828), and taking a field
                // through the pointer copies the sheet (mitcad#5370).
                if self.sheets[si].legacy_sketch.is_empty() {
                    continue;
                }
                let items =
                    std::mem::take(&mut Shared::make_mut(&mut self.sheets[si]).legacy_sketch);
                self.push_sheet_sketch(si, items)?;
            }
        }
        for sheet in &mut self.sheets {
            // Only a sheet with a model space viewport that keeps its own
            // scale is copied to change it; the others stay the pointers
            // they were, so that a command on one sheet copies that sheet
            // only (mitcad#4828, mitcad#5370).
            let moves = sheet.views.iter().any(|view| {
                matches!(view.subject, Some(Subject::ModelSpace { .. })) && view.scale.is_some()
            });
            if !moves {
                continue;
            }
            for view in &mut Shared::make_mut(sheet).views {
                if let Some(Subject::ModelSpace { scale, .. }) = &mut view.subject
                    && let Some(given) = view.scale.take()
                {
                    *scale = given;
                }
            }
        }
        self.turn_frames_left_behind();
        // The views at their sheet's scale take it as it is now
        // (mitcad#6965).
        self.settle_sheet_scales()?;
        let orphan = self.drafting.get().is_some_and(|d| {
            d.papers
                .keys()
                .any(|k| !self.sheets.iter().any(|s| s.paper.as_ref() == Some(k)))
        });
        if orphan {
            let keys: Vec<String> = self.sheets.iter().filter_map(|s| s.paper.clone()).collect();
            if let Ok(d) = self.drafting_mut() {
                d.papers.retain(|k, _| keys.contains(k));
            }
        }
        Ok(())
    }
}

// --- Model space viewports ---------------------------------------------------

/// Why a model space viewport cannot be kept, if it cannot: its window,
/// its scale, its kind (a base view, from which no other view is made).
pub fn check_viewport(window: &Rect, scale: f64, frozen_layers: &[Handle]) -> Result<(), String> {
    if !(window.is_finite() && window.width() > 0.0 && window.height() > 0.0) {
        return Err("a model space viewport's window has a width and a height".to_owned());
    }
    if !(scale.is_finite() && scale > 0.0) {
        return Err("a model space viewport's scale is a positive number".to_owned());
    }
    if frozen_layers.iter().any(|h| h.is_none()) {
        return Err("a model space viewport freezes layers by their handles".to_owned());
    }
    Ok(())
}

/// The part of the segment from `a` along `d` between the parameters
/// `t0` and `t1` (infinite ones allowed) inside `r`, as parameters.
fn clip_params(a: P2, d: P2, mut t0: f64, mut t1: f64, r: &Rect) -> Option<(f64, f64)> {
    let sides = [
        (-d[0], a[0] - r.min[0]),
        (d[0], r.max[0] - a[0]),
        (-d[1], a[1] - r.min[1]),
        (d[1], r.max[1] - a[1]),
    ];
    for (p, q) in sides {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
            continue;
        }
        let t = q / p;
        if p < 0.0 {
            if t > t1 {
                return None;
            }
            t0 = t0.max(t);
        } else {
            if t < t0 {
                return None;
            }
            t1 = t1.min(t);
        }
    }
    (t0.is_finite() && t1.is_finite() && t0 <= t1).then_some((t0, t1))
}

/// The segment from `a` to `b` cut to `r`.
fn clip_segment(a: P2, b: P2, r: &Rect) -> Option<(P2, P2)> {
    let d = [b[0] - a[0], b[1] - a[1]];
    let (t0, t1) = clip_params(a, d, 0.0, 1.0, r)?;
    let at = |t: f64| [a[0] + t * d[0], a[1] + t * d[1]];
    Some((
        if t0 == 0.0 { a } else { at(t0) },
        if t1 == 1.0 { b } else { at(t1) },
    ))
}

/// The pieces of a polyline inside `r`.
fn clip_polyline(points: &[P2], r: &Rect) -> Vec<Vec<P2>> {
    let mut out: Vec<Vec<P2>> = Vec::new();
    let mut run: Vec<P2> = Vec::new();
    for w in points.windows(2) {
        match clip_segment(w[0], w[1], r) {
            Some((p, q)) => {
                if run.last() != Some(&p) {
                    if run.len() >= 2 {
                        out.push(std::mem::take(&mut run));
                    }
                    run.clear();
                    run.push(p);
                }
                run.push(q);
            }
            None => {
                if run.len() >= 2 {
                    out.push(std::mem::take(&mut run));
                }
                run.clear();
            }
        }
    }
    if run.len() >= 2 {
        out.push(run);
    }
    out
}

fn shifted(p: P2, by: P2) -> P2 {
    [p[0] - by[0], p[1] - by[1]]
}

fn visible_edge(curve: ViewCurve) -> ViewEdge {
    ViewEdge {
        visible: true,
        kind: ViewEdgeKind::Sharp,
        curve,
        source: None,
    }
}

/// The curves of one model space curve inside the window, in view
/// coordinates: an arc or a circle wholly inside as itself, a line cut
/// to the window, any other curve as a polyline within `deviation`.
fn curve_edges(curve: &Curve2, window: &Rect, deviation: f64, out: &mut Vec<ViewEdge>) {
    let middle = window.center();
    match curve {
        Curve2::Line { a, b } => {
            if let Some((p, q)) = clip_segment(*a, *b, window) {
                out.push(visible_edge(ViewCurve::Line(
                    shifted(p, middle),
                    shifted(q, middle),
                )));
            }
            return;
        }
        Curve2::Arc {
            center,
            radius,
            start,
            end,
        } if inside(curve, window) => {
            out.push(visible_edge(ViewCurve::Arc {
                center: shifted(*center, middle),
                radius: *radius,
                start: *start,
                end: *end,
            }));
            return;
        }
        Curve2::Circle { center, radius, .. } if inside(curve, window) => {
            out.push(visible_edge(ViewCurve::Arc {
                center: shifted(*center, middle),
                radius: *radius,
                start: 0.0,
                end: TAU,
            }));
            return;
        }
        _ => {}
    }
    let (t0, t1) = curve.domain();
    let mut points = curve.sample(t0, t1);
    // Round curves finer than every five degrees where they are large on
    // the sheet.
    if let Curve2::Arc { radius, .. } | Curve2::Circle { radius, .. } = curve {
        let chord = 2.0 * (2.0 * radius * deviation).max(0.0).sqrt();
        let turn = (t1 - t0).abs() * radius;
        if chord > 0.0 && turn / chord > points.len() as f64 {
            let count = ((turn / chord).ceil() as usize).min(100_000);
            points = (0..=count)
                .map(|i| curve.point(t0 + (t1 - t0) * i as f64 / count as f64))
                .collect();
        }
    }
    for piece in clip_polyline(&points, window) {
        let piece: Vec<P2> = piece.into_iter().map(|p| shifted(p, middle)).collect();
        out.push(visible_edge(if piece.len() == 2 {
            ViewCurve::Line(piece[0], piece[1])
        } else {
            ViewCurve::Polyline(piece)
        }));
    }
}

fn inside(curve: &Curve2, window: &Rect) -> bool {
    mitcad_drafting::rect::curve_inside_rect(curve, window)
}

/// What a model space viewport shows (mitcad#4734): the curves of the
/// model space's entities in its window, straight from the store (the
/// window's query, by chunk) and cut to the window, in view coordinates
/// (model millimetres from the window's middle, which the view's place
/// puts on the sheet), without hidden-line removal; the window's sides as
/// hidden edges, so that the view's box is its window. Left out: entities
/// on layers frozen or off in the drawing or frozen in the viewport,
/// invisible ones, and what has no curves of its own yet (texts,
/// dimensions and block references, drawn by the drafting renderer of
/// mitcad#4737; a hatch's fill, mitcad#4746).
///
/// The window is in the drawing's unit, as its model space is; the view
/// coordinates are millimetres (mitcad#4900): an inch drawing's curves
/// are made 25.4 times larger here, the one place where its lengths meet
/// the sheet, so that `scale` is the sheet's millimetres per model
/// millimetre whatever the drawing's unit (a unitless drawing's taken as
/// millimetres). They are turned as the view is (mitcad#6837), the window's
/// sides too.
pub fn viewport_projection(
    drawing: &Drawing,
    look: &ModelSpaceLook,
    frozen_layers: &[Handle],
) -> ViewProjection {
    let drafting = drawing.drafting.get();
    let (window, scale) = (&look.window, look.scale);
    let mut shown = model_space_projection(drafting, look.mm, window, scale, frozen_layers);
    if !look.turn.is_none() {
        for edge in &mut shown.edges {
            turn_curve(&mut edge.curve, &look.turn);
        }
    }
    shown
}

/// [`viewport_projection`] of a drafting whose model space has `mm`
/// millimetres in a unit.
fn model_space_projection(
    drafting: Option<&Drafting>,
    mm: f64,
    window: &Rect,
    scale: f64,
    frozen_layers: &[Handle],
) -> ViewProjection {
    let mut edges: Vec<ViewEdge> = Vec::new();
    let middle = window.center();
    if let Some(d) = drafting {
        // In the drawing's unit: the deviation on the sheet over the
        // sheet's millimetres per unit.
        let deviation = VIEWPORT_DEVIATION / (scale * mm).max(1e-9);
        let shown = d.model.view(window, 0.0);
        for chunk in &shown.chunks {
            for entity in &chunk.entities {
                // Its layer on and thawed, here too (mitcad#4743).
                if !resolve(&entity.common, &d.tables, None).shown_in(frozen_layers) {
                    continue;
                }
                match &entity.kind {
                    EntityKind::Text(_)
                    | EntityKind::MText(_)
                    | EntityKind::Dimension(_)
                    | EntityKind::Insert(_)
                    | EntityKind::Wipeout(_)
                    | EntityKind::Point(_)
                    | EntityKind::AttDef(_)
                    | EntityKind::Tolerance(_)
                    | EntityKind::ArcDimension(_)
                    | EntityKind::MLeader(_)
                    | EntityKind::Table(_)
                    | EntityKind::Image(_)
                    | EntityKind::Viewport(_)
                    | EntityKind::PdfUnderlay(_) => continue,
                    _ => {}
                }
                match entity.kind.outline() {
                    Outline::Curves { curves, .. } => {
                        for c in &curves {
                            curve_edges(c, window, deviation, &mut edges);
                        }
                    }
                    Outline::Area { boundary, .. } => {
                        for c in &boundary {
                            curve_edges(c, window, deviation, &mut edges);
                        }
                    }
                    Outline::Infinite {
                        base,
                        direction,
                        ray,
                    } => {
                        let t0 = if ray { 0.0 } else { f64::NEG_INFINITY };
                        if let Some((a, b)) =
                            clip_params(base, direction, t0, f64::INFINITY, window)
                        {
                            let at =
                                |t: f64| [base[0] + t * direction[0], base[1] + t * direction[1]];
                            edges.push(visible_edge(ViewCurve::Line(
                                shifted(at(a), middle),
                                shifted(at(b), middle),
                            )));
                        }
                    }
                    Outline::Polygon(_) | Outline::Point(_) | Outline::Nothing => {}
                }
            }
        }
    }
    let corners = window.corners();
    for k in 0..4 {
        edges.push(ViewEdge {
            visible: false,
            kind: ViewEdgeKind::Sharp,
            curve: ViewCurve::Line(
                shifted(corners[k], middle),
                shifted(corners[(k + 1) % 4], middle),
            ),
            source: None,
        });
    }
    if mm != 1.0 {
        for edge in &mut edges {
            in_mm(&mut edge.curve, mm);
        }
    }
    ViewProjection {
        edges,
        ..ViewProjection::default()
    }
}

/// A curve of view coordinates turned about the view's origin.
fn turn_curve(curve: &mut ViewCurve, turn: &Turn) {
    let turned = |p: &mut P2| *p = turn.apply(*p);
    match curve {
        ViewCurve::Line(a, b) => {
            turned(a);
            turned(b);
        }
        ViewCurve::Arc {
            center, start, end, ..
        } => {
            turned(center);
            // A whole circle keeps running from 0 to 2 pi.
            if *end - *start < TAU - 1e-9 {
                *start += turn.radians();
                *end += turn.radians();
            }
        }
        ViewCurve::Polyline(points) => points.iter_mut().for_each(turned),
        ViewCurve::Spline(spline) => {
            spline.poles.iter_mut().for_each(turned);
            spline.points.iter_mut().for_each(turned);
        }
    }
}

/// A curve of view coordinates in the drawing's unit made millimetres.
fn in_mm(curve: &mut ViewCurve, mm: f64) {
    let scaled = |p: &mut P2| *p = [p[0] * mm, p[1] * mm];
    match curve {
        ViewCurve::Line(a, b) => {
            scaled(a);
            scaled(b);
        }
        ViewCurve::Arc { center, radius, .. } => {
            scaled(center);
            *radius *= mm;
        }
        ViewCurve::Polyline(points) => points.iter_mut().for_each(scaled),
        ViewCurve::Spline(spline) => {
            spline.poles.iter_mut().for_each(scaled);
            spline.points.iter_mut().for_each(scaled);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(id: u32, from: P2, to: P2, pen: SketchPen) -> SketchItem {
        SketchItem::Line {
            id,
            from,
            to,
            pen,
            refs: Vec::new(),
            rectangle: None,
        }
    }

    /// Each kind of a sheet's item goes into the paper space and comes
    /// back as it was, its number its handle.
    #[test]
    fn sheet_items_round_trip_through_the_paper_space() {
        let tables = Drafting::new().tables.as_ref().clone();
        let items = [
            line(
                3,
                [1.0, 2.0],
                [30.5, 2.0],
                SketchPen {
                    width: PenWidth::Thick,
                    pattern: PenPattern::Dashed,
                },
            ),
            SketchItem::Arc {
                id: 4,
                center: [10.0, 10.0],
                radius: 5.0,
                start: -0.5,
                end: 2.0,
                pen: SketchPen {
                    width: PenWidth::ExtraThick,
                    pattern: PenPattern::Phantom,
                },
                refs: Vec::new(),
            },
            SketchItem::Text {
                id: 5,
                text: "KEEP\nCLEAR".to_owned(),
                at: [50.0, 60.0],
                height: Some(3.5),
                style: TextStyle::NORMAL,
            },
            SketchItem::Text {
                id: 6,
                text: "NOTE".to_owned(),
                at: [5.0, 6.0],
                height: None,
                style: TextStyle::NORMAL,
            },
            SketchItem::Hatch {
                id: 7,
                at: [70.0, 80.0],
                angle: HatchAngle::Deg135,
                spacing: 4.0,
            },
            // A rectangle's side and a styled text (mitcad#5618).
            SketchItem::Line {
                id: 9,
                from: [40.0, 0.0],
                to: [40.0, 20.0],
                pen: SketchPen::default(),
                refs: Vec::new(),
                rectangle: Some(8),
            },
            SketchItem::Text {
                id: 10,
                text: "GENERAL NOTES".to_owned(),
                at: [5.0, 16.0],
                height: None,
                style: TextStyle {
                    bold: true,
                    italic: true,
                    underline: true,
                },
            },
            SketchItem::Text {
                id: 11,
                text: "UNDERLINED".to_owned(),
                at: [5.0, 26.0],
                height: None,
                style: TextStyle {
                    underline: true,
                    ..TextStyle::NORMAL
                },
            },
        ];
        for item in &items {
            let handle = Handle(u64::from(item.id()));
            let entity = sketch_entity(item, handle, &tables, None);
            assert_eq!(entity.handle, handle);
            let back = sketch_item_of(&entity, &tables).expect("bridged");
            assert_eq!(&back, item);
        }
    }

    /// A side made loose and a text set back to Normal lose MitCad's
    /// extended data; another application's stays (mitcad#5618).
    #[test]
    fn a_sheet_items_extended_data_follows_its_edits() {
        let tables = Drafting::new().tables.as_ref().clone();
        let side = SketchItem::Line {
            id: 4,
            from: [0.0, 0.0],
            to: [10.0, 0.0],
            pen: SketchPen::default(),
            refs: Vec::new(),
            rectangle: Some(4),
        };
        let mut entity = sketch_entity(&side, Handle(4), &tables, None);
        entity.common.attached.xdata.push(XData {
            app: "OTHER_APP".to_owned(),
            groups: vec![RawGroup::new(1000, "kept")],
        });
        let mut loose = side.clone();
        loose.set_rectangle(None);
        let edited = sketch_entity(&loose, Handle(4), &tables, Some(&entity.common));
        assert_eq!(sketch_item_of(&edited, &tables), Some(loose));
        let apps: Vec<&str> = edited
            .common
            .attached
            .xdata
            .iter()
            .map(|x| x.app.as_str())
            .collect();
        assert_eq!(apps, ["OTHER_APP"]);
        let styled = SketchItem::Text {
            id: 5,
            text: "NOTE".to_owned(),
            at: [0.0, 0.0],
            height: None,
            style: TextStyle {
                bold: true,
                ..TextStyle::NORMAL
            },
        };
        let entity = sketch_entity(&styled, Handle(5), &tables, None);
        let normal = SketchItem::Text {
            id: 5,
            text: "NOTE".to_owned(),
            at: [0.0, 0.0],
            height: None,
            style: TextStyle::NORMAL,
        };
        let edited = sketch_entity(&normal, Handle(5), &tables, Some(&entity.common));
        assert!(edited.common.attached.xdata.is_empty());
        assert_eq!(sketch_item_of(&edited, &tables), Some(normal));
    }

    #[test]
    fn segments_and_lines_are_cut_to_the_window() {
        let r = Rect::new([0.0, 0.0], [10.0, 10.0]);
        assert_eq!(
            clip_segment([-5.0, 5.0], [15.0, 5.0], &r),
            Some(([0.0, 5.0], [10.0, 5.0]))
        );
        assert_eq!(clip_segment([-5.0, 20.0], [15.0, 20.0], &r), None);
        assert_eq!(
            clip_segment([2.0, 2.0], [3.0, 3.0], &r),
            Some(([2.0, 2.0], [3.0, 3.0]))
        );
        let (a, b) = clip_params([5.0, 5.0], [1.0, 0.0], f64::NEG_INFINITY, f64::INFINITY, &r)
            .expect("crosses");
        assert_eq!((a, b), (-5.0, 5.0));
        // A polyline leaving and coming back is two pieces.
        let pieces = clip_polyline(
            &[[1.0, 1.0], [5.0, 20.0], [9.0, 1.0]],
            &Rect::new([0.0, 0.0], [10.0, 10.0]),
        );
        assert_eq!(pieces.len(), 2);
    }

    /// An inch drawing's model space viewport: its window in inches, its
    /// curves on the sheet in millimetres (mitcad#4900).
    #[test]
    fn a_viewport_of_an_inch_drawing_shows_it_in_millimetres() {
        use mitcad_drafting::Units;
        use mitcad_drafting::entity::Circle;

        let mut d = Drafting::new_in(DrawingUnits::of(Units::Inches), Handle(1));
        let layer = d.tables.current_layer;
        d.add(
            &SpaceId::Model,
            Common::on(layer),
            EntityKind::Line(Line {
                start: [0.0, 0.0],
                end: [2.0, 0.0],
            }),
        );
        d.add(
            &SpaceId::Model,
            Common::on(layer),
            EntityKind::Circle(Circle {
                center: [1.0, 1.0],
                radius: 0.5,
            }),
        );
        let window = Rect::new([-1.0, -1.0], [3.0, 3.0]);
        let mm = DrawingDrafting::of(d.clone()).units().to_mm(1.0);
        assert_eq!(mm, 25.4);
        let view = model_space_projection(Some(&d), mm, &window, 0.5, &[]);
        let visible: Vec<&ViewCurve> = view
            .edges
            .iter()
            .filter(|e| e.visible)
            .map(|e| &e.curve)
            .collect();
        // From the window's middle (1, 1) in inches.
        let line = ViewCurve::Line([-25.4, -25.4], [25.4, -25.4]);
        assert!(visible.contains(&&line));
        let circle = visible
            .iter()
            .find_map(|c| match c {
                ViewCurve::Arc { center, radius, .. } => Some((*center, *radius)),
                _ => None,
            })
            .expect("the circle");
        assert_eq!(circle, ([0.0, 0.0], 12.7));
        // The window's sides: 4 inches, 101.6 mm.
        let sides: Vec<&ViewCurve> = view
            .edges
            .iter()
            .filter(|e| !e.visible)
            .map(|e| &e.curve)
            .collect();
        assert_eq!(sides.len(), 4);
        let bottom = ViewCurve::Line([-50.8, -50.8], [50.8, -50.8]);
        assert!(sides.contains(&&bottom));
        // A millimetre drawing's are as they are.
        let metric = model_space_projection(Some(&Drafting::new()), 1.0, &window, 0.5, &[]);
        let bottom = ViewCurve::Line([-2.0, -2.0], [2.0, -2.0]);
        assert!(metric.edges.iter().any(|e| e.curve == bottom));

        // The standard line types give the sheets' pens, an older file's
        // CHAIN too.
        let tables = d.tables.as_ref();
        for (name, pattern) in [
            ("CENTER", PenPattern::Chain),
            ("DASHED", PenPattern::Dashed),
            ("PHANTOM", PenPattern::Phantom),
            ("Continuous", PenPattern::Continuous),
        ] {
            let h = tables.linetypes.by_name(name).map(|l| l.handle);
            let h = h.unwrap_or_else(|| panic!("{name}"));
            assert_eq!(linetype_pattern(tables, LinetypeRef::Handle(h)), pattern);
        }
        assert_eq!(pattern_linetype(PenPattern::Chain), "CENTER");
    }
}
