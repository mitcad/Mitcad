// SPDX-License-Identifier: MIT
//! A drawing sheet duplicated, and a group of a sheet's items copied and
//! pasted (mitcad#3651): one clone and remap shared by both.
//!
//! What is copied ([`SheetItems`]) are definitions, as the design file
//! keeps them: whole views with everything on them (their annotations,
//! the lines, arcs, texts and hatches drawn in them, their local
//! sections), annotations and drawn items of views that are not copied
//! (each with its view's id), text notes and what is drawn on the sheet.
//! Pasted ([`Drawing::paste_items`]) each item takes a fresh id of the
//! drawing, so that it is edited and deleted on its own; what refers to an
//! item copied with it follows it (a view's parent, a center pattern or
//! centerline a pick stands on, the lines a sketched local section runs
//! along). Model references (bodies, occurrences, edges, faces) stay as
//! they are, so the copies follow the design as the originals do; a
//! view's automatic center marks and model items stay its settings.
//!
//! What cannot be shared in a drawing is given anew: a copied section's or
//! detail's letter becomes the next free one, and a copied datum label's
//! letter the next free datum letter, the frames copied with it following
//! it. An item whose parent view or owner is neither copied with it nor on
//! the sheet it is pasted on is refused in words, the drawing unchanged;
//! a view that is on another sheet than its parent (mitcad#6961) is copied
//! with the same parent.
//!
//! Views of linked designs' drawings on the sheet (mitcad#3661) are copied
//! and pasted as the views are, each with a fresh view id (mitcad#3893).
//! Pasted into another drawing of the same design ([`PasteSource`],
//! mitcad#3893) the model references still hold, but view ids are the
//! drawing's own: a view needs its parent copied with it, and annotations
//! need their view copied with them. Into another design only what does
//! not refer to the model goes: text notes and lines, arcs, texts and
//! hatches drawn on the sheet with no point on a view's geometry.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use super::P2;
use super::annotate_def::{Drawn, SheetNote, SketchItem, ViewAnnotation, ViewPick};
use super::def::{Drawing, DrawingSheet, DrawingView, LinkedView, ViewKind};
use super::drawn_def::DrawnAnnotation;
use super::parameter_table_def::SheetParameterTable;

/// Why an annotation of what is drawn on the sheet (mitcad#5553) is not
/// copied without what it picks.
const NO_DRAWN: &str = "a dimension of lines or circles drawn on the sheet needs them: copy \
                        them together";
/// Why inspection items alone are not copied (mitcad#6963).
const NO_INSPECTION: &str = "inspection balloons, fiducials and inspection tables are not copied: \
                             each inspection item is numbered once in its drawing";
use super::sheet_names::is_default_sheet_name;
use crate::notice::FeatureError;

/// Annotations and drawn items of a view copied without the view: pasted
/// onto that view again, which must be on the sheet they are pasted on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewItems {
    /// The view they are on.
    pub view: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub annotations: Vec<ViewAnnotation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sketch: Vec<SketchItem>,
}

/// A group of a sheet's items as copied: what `copy_drawing_items` gives
/// and `paste_drawing_items` takes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SheetItems {
    /// Whole views, in their sheet's order (a parent before its views).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub views: Vec<DrawingView>,
    /// Annotations and drawn items of views not copied, by view.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub view_items: Vec<ViewItems>,
    /// Text notes on the sheet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<SheetNote>,
    /// Lines, arcs and texts drawn on the sheet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sketch: Vec<SketchItem>,
    /// The middle of the group's places on the sheet (mm): its views'
    /// places, its tables' corners, its notes' and drawn items' points.
    /// Pasted at a point, the group moves by that point less this.
    #[serde(default)]
    pub anchor: P2,
    /// Views of linked designs' drawings (mitcad#3661, mitcad#3893).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub linked: Vec<LinkedView>,
    /// Annotations of what is drawn on the sheet (mitcad#5553), each
    /// copied with the lines, arcs and circles it picks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drawn_annotations: Vec<DrawnAnnotation>,
    /// Tables of the design's parameters (mitcad#8220): pasted into another
    /// design they list that design's, as the `{param:…}` of a pasted note
    /// shows that design's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parameter_tables: Vec<SheetParameterTable>,
}

/// Where copied items come from, seen from the drawing they are pasted
/// into (mitcad#3893).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PasteSource {
    /// The same drawing: a view's parent or an annotation's view may be on
    /// the sheet pasted on.
    #[default]
    SameDrawing,
    /// Another drawing of the same design: the model references hold, the
    /// view ids do not.
    OtherDrawing,
    /// Another design: nothing that refers to its model holds.
    OtherDesign,
}

/// The ids pasted items got.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pasted {
    /// The views, in their order.
    pub views: Vec<u32>,
    /// The annotations, notes and drawn items pasted on their own (those
    /// on pasted views come with them).
    pub annotations: Vec<u32>,
}

/// Why a view is not pasted without its parent view.
const NO_PARENT: &str = "a projected, section or detail view needs its parent view: \
                         copy them together, or paste it onto its parent's sheet";

/// Why an annotation or a drawn item is not pasted without its view.
const NO_OWNER: &str = "an annotation or a line drawn in a view needs its view: \
                        copy them together, or paste it onto its view's sheet";

/// Why a view is not pasted into another drawing without its parent view.
const NO_PARENT_ELSEWHERE: &str = "a projected, section or detail view needs its parent view: \
                                   copy them together to paste it into another drawing";

/// Why an annotation or a drawn item is not pasted into another drawing
/// without its view.
const NO_OWNER_ELSEWHERE: &str = "an annotation or a line drawn in a view needs its view: \
                                  copy them together to paste it into another drawing";

/// Why a page of the Notebook is not pasted into another design
/// (mitcad#8137).
const OTHER_NOTEBOOK: &str = "a page of the Notebook is shown only on drawings of its own \
                              design: leave it out of the selection";
/// Why views and what refers to the model are not pasted into another
/// design.
const OTHER_DESIGN: &str = "views and items attached to the model are pasted only into \
                            a drawing of the design they were copied from; text notes and \
                            lines drawn on the sheet can be pasted into another design";

fn plus(a: P2, b: P2) -> P2 {
    [a[0] + b[0], a[1] + b[1]]
}

/// A drawn item's point on its sheet: a line's middle, an arc's centre, a
/// text's or a hatch's point.
fn sketch_point(item: &SketchItem) -> P2 {
    match item {
        SketchItem::Line { from, to, .. } => [(from[0] + to[0]) / 2.0, (from[1] + to[1]) / 2.0],
        SketchItem::Arc { center, .. } => *center,
        SketchItem::Text { at, .. } | SketchItem::Hatch { at, .. } => *at,
    }
}

/// A drawn item with its copy's id from `ids`, moved by `by`; a side of a
/// rectangle a side of the copied rectangle (mitcad#5357), loose when its
/// rectangle's first side is not copied with it.
fn sketch_moved(item: &SketchItem, ids: &HashMap<u32, u32>, by: P2) -> SketchItem {
    let new_id = ids[&item.id()];
    let mut out = item.clone();
    out.set_rectangle(item.rectangle().and_then(|r| ids.get(&r).copied()));
    match &mut out {
        SketchItem::Line { id, from, to, .. } => {
            *id = new_id;
            *from = plus(*from, by);
            *to = plus(*to, by);
        }
        SketchItem::Arc { id, center, .. } => {
            *id = new_id;
            *center = plus(*center, by);
        }
        SketchItem::Text { id, at, .. } | SketchItem::Hatch { id, at, .. } => {
            *id = new_id;
            *at = plus(*at, by);
        }
    }
    out
}

/// A pick's drawn line or circle (mitcad#1693) on an annotation copied
/// with it: the copy's.
fn remap_pick(pick: &mut ViewPick, ids: &HashMap<u32, u32>) {
    let Some(drawn) = &mut pick.drawn else {
        return;
    };
    let owner = match drawn {
        Drawn::PatternCircle { pattern } | Drawn::PatternLine { pattern } => pattern,
        Drawn::Centerline { centerline } => centerline,
        Drawn::EdgeExtension { extension } => extension,
        // An edge extension's line, a line drawn in the view (mitcad#4500).
        Drawn::ExtensionLine { extension } => extension,
        Drawn::ViewLine { line } => line,
        // A circle or an arc drawn in the view (mitcad#6705).
        Drawn::ViewArc { arc } => arc,
        Drawn::AxisCenterline { mark: Some(mark) } => mark,
        Drawn::CenterMark { .. } | Drawn::AxisCenterline { mark: None } => return,
        // A thread's lines (mitcad#4573): of the model, no annotation's.
        Drawn::Thread => return,
        // The line across a thread's end (mitcad#5472), of the model too.
        Drawn::ThreadEnd { .. } => return,
    };
    if let Some(new) = ids.get(owner) {
        *owner = *new;
    }
}

/// The ids, letters and places an annotation and the drawn items copied
/// with it take.
struct Remap<'a> {
    ids: &'a HashMap<u32, u32>,
    datums: &'a BTreeMap<String, String>,
    offset: P2,
}

impl Remap<'_> {
    fn annotation(&self, source: &ViewAnnotation) -> ViewAnnotation {
        let mut a = source.clone();
        a.id = self.ids[&source.id];
        // Its reference edge too (mitcad#5429).
        for pick in a.all_picks_mut() {
            remap_pick(pick, self.ids);
        }
        if let Some(letter) = &mut a.letter
            && let Some(new) = self.datums.get(letter.as_str())
        {
            letter.clone_from(new);
        }
        if let Some(frame) = &mut a.frame {
            for datum in &mut frame.datums {
                if let Some(new) = self.datums.get(datum.as_str()) {
                    datum.clone_from(new);
                }
            }
        }
        // A table stands on the sheet whatever its view's place
        // (mitcad#752): it moves with the group.
        if let Some(table) = &mut a.table {
            table.place = plus(table.place, self.offset);
        }
        a
    }

    /// A line, an arc, a text or a hatch drawn in a view: its view's
    /// coordinates, so it moves with its view and keeps its place.
    fn view_sketch(&self, source: &SketchItem) -> SketchItem {
        let mut item = sketch_moved(source, self.ids, [0.0, 0.0]);
        for pick in item.refs_mut() {
            remap_pick(pick, self.ids);
        }
        item
    }
}

impl Drawing {
    /// The items of its sheet `si` with these ids copied (mitcad#3651):
    /// the views whole, the annotations, notes and drawn items of
    /// `annotations` (one on a view copied comes with its view; one drawn
    /// on the sheet from its paper space, mitcad#4734, found by its handle).
    /// An id the sheet does not have is refused, as is nothing at all.
    pub fn sheet_items(
        &self,
        si: usize,
        views: &[u32],
        annotations: &[u32],
    ) -> Result<SheetItems, String> {
        let Some(sheet) = self.sheets.get(si) else {
            return Err(format!("{} has no sheet {si}", self.name));
        };
        let own: Vec<SketchItem> = annotations
            .iter()
            .filter_map(|id| self.sheet_sketch_item(si, *id))
            .chain(sheet.legacy_sketch.iter().cloned())
            .collect();
        sheet.items(&own, views, annotations)
    }
}

impl DrawingSheet {
    /// The items of this sheet with these ids copied ([`Drawing::sheet_items`]),
    /// `own` holding (at least) the items drawn on the sheet asked for.
    fn items(
        &self,
        own: &[SketchItem],
        views: &[u32],
        annotations: &[u32],
    ) -> Result<SheetItems, String> {
        if views.is_empty() && annotations.is_empty() {
            return Err("nothing is selected to copy".to_owned());
        }
        if let Some(gone) = views
            .iter()
            .find(|id| self.view(**id).is_none() && self.linked_view(**id).is_none())
        {
            return Err(FeatureError::new("a view to copy is not on this sheet")
                .with_detail(format!("view {gone} is not on the sheet"))
                .text());
        }
        let mut out = SheetItems::default();
        let mut found: Vec<u32> = Vec::new();
        let mut points: Vec<P2> = Vec::new();
        let tables = |list: &[ViewAnnotation], points: &mut Vec<P2>| {
            points.extend(
                list.iter()
                    .filter_map(|a| a.table.as_ref().map(|t| t.place)),
            );
        };
        for view in &self.views {
            if views.contains(&view.id) {
                points.push(view.place);
                tables(&view.annotations, &mut points);
                out.views.push(view.clone());
                found.extend(view.annotations.iter().map(|a| a.id));
                found.extend(view.sketch.iter().map(SketchItem::id));
                continue;
            }
            let own: Vec<ViewAnnotation> = view
                .annotations
                .iter()
                .filter(|a| annotations.contains(&a.id))
                .cloned()
                .collect();
            let sketch: Vec<SketchItem> = view
                .sketch
                .iter()
                .filter(|k| annotations.contains(&k.id()))
                .cloned()
                .collect();
            if own.is_empty() && sketch.is_empty() {
                continue;
            }
            tables(&own, &mut points);
            found.extend(own.iter().map(|a| a.id));
            found.extend(sketch.iter().map(SketchItem::id));
            out.view_items.push(ViewItems {
                view: view.id,
                annotations: own,
                sketch,
            });
        }
        // Linked designs' views (mitcad#3893), at their places.
        for linked in self.linked.iter().filter(|l| views.contains(&l.id)) {
            points.push(linked.place);
            out.linked.push(linked.clone());
        }
        for note in self.notes.iter().filter(|n| annotations.contains(&n.id)) {
            points.push(note.at);
            found.push(note.id);
            out.notes.push(note.clone());
        }
        for item in own.iter().filter(|k| annotations.contains(&k.id())) {
            points.push(sketch_point(item));
            found.push(item.id());
            out.sketch.push(item.clone());
        }
        // Annotations of what is drawn on the sheet (mitcad#5553), with
        // every item they pick.
        for drawn in self
            .drawn_annotations
            .iter()
            .filter(|a| annotations.contains(&a.id()))
        {
            if let Some(missing) = drawn
                .drawn
                .iter()
                .find(|p| !out.sketch.iter().any(|k| k.id() == p.item))
            {
                return Err(FeatureError::new(NO_DRAWN)
                    .with_detail(format!(
                        "annotation {} picks item {}, which is not copied",
                        drawn.id(),
                        missing.item
                    ))
                    .text());
            }
            found.push(drawn.id());
            out.drawn_annotations.push(drawn.clone());
        }
        for table in self
            .parameter_tables
            .iter()
            .filter(|t| annotations.contains(&t.id))
        {
            points.push(table.table.place);
            found.push(table.id);
            out.parameter_tables.push(table.clone());
        }
        // Inspection items (mitcad#6963) are not copied, as each is
        // numbered once in its drawing: left out of what is copied with
        // them, refused alone.
        let inspection: Vec<u32> = self.inspection.ids().collect();
        if found.is_empty()
            && out.views.is_empty()
            && out.linked.is_empty()
            && annotations.iter().any(|id| inspection.contains(id))
        {
            return Err(NO_INSPECTION.to_owned());
        }
        if let Some(gone) = annotations
            .iter()
            .find(|id| !found.contains(id) && !inspection.contains(id))
        {
            return Err(FeatureError::new("an item to copy is not on this sheet")
                .with_detail(format!("annotation {gone} is not on the sheet"))
                .text());
        }
        if let Some(first) = points.first() {
            let (mut lo, mut hi) = (*first, *first);
            for p in &points {
                for k in 0..2 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
            out.anchor = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
        }
        Ok(out)
    }
}

impl Drawing {
    /// Whether the views `id` and `parent` are on two sheets of the drawing
    /// (mitcad#6961): a copy of such a view may be on another sheet than
    /// its parent too.
    fn is_apart(&self, id: u32, parent: u32) -> bool {
        match (self.find_view(id), self.find_view(parent)) {
            (Some((own, _)), Some((of, _))) => own != of,
            _ => false,
        }
    }

    /// Pastes copied items onto its sheet `sheet`, moved by `offset` (sheet
    /// mm; what is drawn in a view and the annotations on a view keep
    /// their place on it), each with a fresh id (mitcad#3651). `datum`
    /// gives a free datum letter besides those it is given (the design's
    /// letters are one set with the drawings', so the document gives
    /// them). Refused, the drawing unchanged, when an item's parent view or
    /// owner is neither pasted with it nor on the sheet.
    pub fn paste_items(
        &mut self,
        sheet: usize,
        items: &SheetItems,
        offset: P2,
        datum: &mut dyn FnMut(&[String]) -> Result<String, String>,
    ) -> Result<Pasted, String> {
        self.paste_items_from(sheet, items, offset, PasteSource::SameDrawing, datum)
    }

    /// [`Drawing::paste_items`] of items copied from `source` (mitcad#3893):
    /// from another drawing a view's parent and an annotation's view must
    /// be copied with it, from another design only what does not refer to
    /// the model is pasted; else refused in words, the drawing unchanged.
    pub fn paste_items_from(
        &mut self,
        sheet: usize,
        items: &SheetItems,
        offset: P2,
        source: PasteSource,
        datum: &mut dyn FnMut(&[String]) -> Result<String, String>,
    ) -> Result<Pasted, String> {
        if source == PasteSource::OtherDesign
            && (!items.views.is_empty()
                || !items.linked.is_empty()
                || !items.view_items.is_empty()
                || items.sketch.iter().any(SketchItem::refers))
        {
            return Err(OTHER_DESIGN.to_owned());
        }
        // A page is a page of its design's Notebook (mitcad#8137): its
        // number is another page's here.
        if source == PasteSource::OtherDesign
            && items.notes.iter().any(|n| n.notebook_page.is_some())
        {
            return Err(OTHER_NOTEBOOK.to_owned());
        }
        let same = source == PasteSource::SameDrawing;
        if self.cut_sheet.is_some() {
            return Err(format!(
                "{} is a cut sheet: it holds components only, nothing is pasted onto it",
                self.name
            ));
        }
        let Some(target) = self.sheets.get(sheet) else {
            return Err(format!("{} has no sheet {sheet}", self.name));
        };
        // Fresh view ids, then fresh annotation ids (one set for
        // annotations, notes and drawn items).
        // The linked designs' views (mitcad#3893) after the views: one set
        // of ids.
        let mut fresh_views = self.next_view_id()..;
        let views: HashMap<u32, u32> = items
            .views
            .iter()
            .zip(&mut fresh_views)
            .map(|(view, id)| (view.id, id))
            .collect();
        let linked_ids: Vec<u32> = items
            .linked
            .iter()
            .zip(&mut fresh_views)
            .map(|(_, id)| id)
            .collect();
        // Each parent and owner there: on the sheet only in the drawing
        // copied from, whose view ids they are.
        for view in &items.views {
            if let Some(parent) = view.kind.parent()
                && !views.contains_key(&parent)
                && (!same || target.view(parent).is_none())
                && !(same && self.is_apart(view.id, parent))
            {
                let detail = format!("view {}'s parent view {parent} is not there", view.id);
                let why = if same { NO_PARENT } else { NO_PARENT_ELSEWHERE };
                return Err(FeatureError::new(why).with_detail(detail).text());
            }
        }
        for owned in &items.view_items {
            if !same {
                let detail = format!("view {} is in the drawing copied from", owned.view);
                return Err(FeatureError::new(NO_OWNER_ELSEWHERE)
                    .with_detail(detail)
                    .text());
            }
            if target.view(owned.view).is_none() {
                let detail = format!("view {} is not on the sheet", owned.view);
                return Err(FeatureError::new(NO_OWNER).with_detail(detail).text());
            }
        }
        let mut next_id = self.next_annotation_id();
        let mut ids: HashMap<u32, u32> = HashMap::new();
        let mut fresh = |id: u32| {
            ids.entry(id).or_insert_with(|| {
                let new = next_id;
                next_id += 1;
                new
            });
        };
        let mut letters: Vec<String> = Vec::new();
        for view in &items.views {
            view.annotations.iter().for_each(|a| fresh(a.id));
            view.sketch.iter().for_each(|k| fresh(k.id()));
            letters.extend(view.annotations.iter().filter_map(|a| a.letter.clone()));
        }
        for owned in &items.view_items {
            owned.annotations.iter().for_each(|a| fresh(a.id));
            owned.sketch.iter().for_each(|k| fresh(k.id()));
            letters.extend(owned.annotations.iter().filter_map(|a| a.letter.clone()));
        }
        items.notes.iter().for_each(|n| fresh(n.id));
        items.sketch.iter().for_each(|k| fresh(k.id()));
        items.drawn_annotations.iter().for_each(|a| fresh(a.id()));
        items.parameter_tables.iter().for_each(|t| fresh(t.id));
        // Each datum letter is one label's: the copies take free ones.
        let mut datums: BTreeMap<String, String> = BTreeMap::new();
        for letter in letters {
            if datums.contains_key(&letter) {
                continue;
            }
            let taken: Vec<String> = datums.values().cloned().collect();
            let new = datum(&taken)?;
            datums.insert(letter, new);
        }
        let remap = Remap {
            ids: &ids,
            datums: &datums,
            offset,
        };
        let mut pasted = Pasted::default();
        for source in &items.views {
            let mut view = source.clone();
            view.id = views[&source.id];
            // A copied model space view takes the next number of its own
            // (mitcad#6105) when the drawing is given to the document.
            view.model_space_number = None;
            match &mut view.kind {
                ViewKind::Projected { parent, .. }
                | ViewKind::Detail { parent, .. }
                | ViewKind::Auxiliary { parent, .. } => {
                    if let Some(new) = views.get(parent) {
                        *parent = *new;
                    }
                }
                ViewKind::Section {
                    parent: Some(parent),
                    ..
                } => {
                    if let Some(new) = views.get(parent) {
                        *parent = *new;
                    }
                }
                ViewKind::Section { parent: None, .. } | ViewKind::Base { .. } => {}
            }
            // A section's or a detail's letter is the drawing's: the next
            // free one (those pasted before it taken).
            // An auxiliary view's too (mitcad#5184).
            if let Some(letter) = view.kind.letter_mut() {
                *letter = self.next_letter();
            }
            view.place = plus(view.place, offset);
            view.annotations = source
                .annotations
                .iter()
                .map(|a| remap.annotation(a))
                .collect();
            view.sketch = source.sketch.iter().map(|k| remap.view_sketch(k)).collect();
            // Another drawing has a drafting of its own: a handle of this
            // one's would name something else there (mitcad#6831).
            if !same {
                for sketch in &mut view.sketches {
                    sketch.leave_drafting();
                }
            }
            for local in &mut view.local_sections {
                for id in &mut local.sketch {
                    if let Some(new) = ids.get(id) {
                        *id = *new;
                    }
                }
                // Its depth's view (mitcad#3854): the copy's when copied
                // with it.
                if let Some(depth_from) = &mut local.depth_from
                    && let Some(new) = views.get(&depth_from.view)
                {
                    depth_from.view = *new;
                }
            }
            pasted.views.push(view.id);
            self.sheets[sheet].views.push(view);
        }
        // The copies' parents on other sheets (mitcad#6961).
        self.link_sheets();
        for (source, id) in items.linked.iter().zip(linked_ids) {
            pasted.views.push(id);
            self.sheets[sheet].linked.push(LinkedView {
                id,
                place: plus(source.place, offset),
                ..source.clone()
            });
        }
        for owned in &items.view_items {
            let target = &mut self.sheets[sheet];
            let Some(view) = target.views.iter_mut().find(|v| v.id == owned.view) else {
                continue; // checked above
            };
            for a in &owned.annotations {
                let copy = remap.annotation(a);
                pasted.annotations.push(copy.id);
                view.annotations.push(copy);
            }
            for k in &owned.sketch {
                let copy = remap.view_sketch(k);
                pasted.annotations.push(copy.id());
                view.sketch.push(copy);
            }
        }
        let target = &mut self.sheets[sheet];
        for note in &items.notes {
            let mut copy = note.clone();
            copy.id = ids[&note.id];
            copy.at = plus(copy.at, offset);
            pasted.annotations.push(copy.id);
            target.notes.push(copy);
        }
        // Into the sheet's paper space (mitcad#4734), each id its handle.
        let drawn: Vec<SketchItem> = items
            .sketch
            .iter()
            .map(|item| sketch_moved(item, &ids, offset))
            .collect();
        if !drawn.is_empty() {
            pasted
                .annotations
                .extend(self.push_sheet_sketch(sheet, drawn)?);
        }
        // Annotations of what is drawn on the sheet (mitcad#5553): on the
        // copies of the items they pick, their places kept from those.
        for source in &items.drawn_annotations {
            let mut copy = source.clone();
            copy.annotation.id = ids[&source.id()];
            for pick in &mut copy.drawn {
                if let Some(new) = ids.get(&pick.item) {
                    pick.item = *new;
                }
            }
            if let Some(at) = &mut copy.annotation.at {
                *at = plus(*at, offset);
            }
            pasted.annotations.push(copy.id());
            self.sheets[sheet].drawn_annotations.push(copy);
        }
        for source in &items.parameter_tables {
            let mut copy = source.clone();
            copy.id = ids[&source.id];
            copy.table.place = plus(copy.table.place, offset);
            pasted.annotations.push(copy.id);
            self.sheets[sheet].parameter_tables.push(copy);
        }
        Ok(pasted)
    }

    /// Duplicates its sheet `index` right after it (mitcad#3651): its size,
    /// orientation, projection, units, template, title block, automatic
    /// annotations and hatching, with copies of its views, linked views,
    /// annotations, text notes and what is drawn on it ([`Drawing::paste_items`] at the
    /// same places). Named the next free `Sheet<n>` when the source has a
    /// default name, else `<name> Copy` (`<name> Copy 2`, … when taken).
    /// The duplicate's place.
    pub fn duplicate_sheet(
        &mut self,
        index: usize,
        datum: &mut dyn FnMut(&[String]) -> Result<String, String>,
    ) -> Result<usize, String> {
        if self.cut_sheet.is_some() {
            return Err(format!(
                "{} is a cut sheet: it keeps one sheet, which is not duplicated",
                self.name
            ));
        }
        let Some(source) = self.sheets.get(index).cloned() else {
            return Err(format!("{} has no sheet {index}", self.name));
        };
        let name = self.copy_sheet_name(&source.name);
        let sheet = DrawingSheet {
            name,
            views: Vec::new(),
            linked: Vec::new(),
            notes: Vec::new(),
            legacy_sketch: Vec::new(),
            drawn_annotations: Vec::new(),
            // Leaders and offsets between views (mitcad#5816) name the
            // views of their own sheet: the copy's views take new ids.
            links: Vec::new(),
            // Each inspection item is numbered once in the drawing
            // (mitcad#6963): the copy starts without any.
            inspection: Default::default(),
            // Pasted below, each with an id of its own.
            parameter_tables: Vec::new(),
            // A paper space of its own, given when its items are pasted.
            paper: None,
            // The copy of a page of assembly instructions is the user's own
            // sheet (mitcad#7285): the pages stay one of each.
            page: None,
            ..DrawingSheet::clone(&source)
        };
        let at = index + 1;
        let views: Vec<u32> = source.views.iter().map(|v| v.id).collect();
        // What is drawn on it: every item of its paper space the sheets'
        // items are (copying them all walks them all, as it must).
        let own = self.sheet_sketch(index);
        let annotations: Vec<u32> = source
            .notes
            .iter()
            .map(|n| n.id)
            .chain(own.iter().map(SketchItem::id))
            .chain(source.legacy_sketch.iter().map(SketchItem::id))
            .chain(source.drawn_annotations.iter().map(DrawnAnnotation::id))
            .chain(source.parameter_tables.iter().map(|t| t.id))
            .collect();
        let own: Vec<SketchItem> = own
            .into_iter()
            .chain(source.legacy_sketch.iter().cloned())
            .collect();
        self.sheets.insert(at, sheet.into());
        // Linked designs' views (mitcad#3661) copied at their places with
        // fresh ids, which are of the drawing's views' kind.
        for linked in &source.linked {
            let id = self.next_view_id();
            self.sheets[at].linked.push(LinkedView {
                id,
                ..linked.clone()
            });
        }
        if !views.is_empty() || !annotations.is_empty() {
            let items = source.items(&own, &views, &annotations)?;
            self.paste_items(at, &items, [0.0, 0.0], datum)?;
        }
        Ok(at)
    }

    /// A free name for a copy of the sheet named `name`.
    fn copy_sheet_name(&self, name: &str) -> String {
        if is_default_sheet_name(name) {
            return self.free_sheet_name();
        }
        let taken = |candidate: &str| self.sheets.iter().any(|s| s.name == candidate);
        let first = format!("{name} Copy");
        if !taken(&first) {
            return first;
        }
        (2..)
            .map(|n| format!("{name} Copy {n}"))
            .find(|candidate| !taken(candidate))
            .expect("a free name")
    }
}
