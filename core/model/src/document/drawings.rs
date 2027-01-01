// SPDX-License-Identifier: MIT
//! Drawings kept in the design (mitcad#707, `crate::drawing::def`): the
//! root's and each component's Drawings folder. A drawing stores its
//! definition only; its lines are projected from the model when the
//! `drawing` query asks (`model-api/src/drawings.rs`). Adding, changing and deleting
//! one is an undo step that recomputes nothing.
//!
//! A component's drawings belong to it: a copy of the component (Paste
//! New, Insert Component as a copy) brings copies of them, with their
//! bodies, occurrences and parameters mapped, and deleting the component deletes them.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use super::components::{recorded_link_path, resolve_path};
use super::copy::{CopiedParameters, CopySource};
use super::{DocState, Document, ModelError, invalid};
use crate::drawing::def::{Drawing, DrawingSheet, DrawingUid, LinkedView, Subject, SubjectBody};
use crate::drawing::model_refs::{ModelRef, set};
use crate::drawing::review_def::{self, Placed};
use crate::drawing::shared::{SharedDrawing, SharedSheet, same_drawings};
use crate::drawing::view_sketch_def::ViewSketch;
use crate::features::OccurrencePath;
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::tables::Tables;

impl DocState {
    /// What each sheet shows of the other sheets' views (mitcad#6961)
    /// worked out again in the drawings an edit of the design changed, so
    /// that it holds whatever the edit did to a view (its bodies renumbered,
    /// its Display State renamed): those that are not the pointers `before`
    /// has at their places. The others are not looked into.
    pub(super) fn link_drawing_sheets(&mut self, before: &DocState) {
        for (i, drawing) in self.drawings.iter_mut().enumerate() {
            let same = before
                .drawings
                .get(i)
                .is_some_and(|was| SharedDrawing::ptr_eq(was, drawing));
            if !same {
                SharedDrawing::change(drawing, Drawing::link_sheets);
            }
        }
    }

    /// The drawings' dimensional constraints follow the design's
    /// parameters their expressions use (mitcad#4753): their values worked
    /// out again and their groups solved. Only drawings with constraints
    /// are looked into; the others stay shared. After an edit of tables
    /// alone, `before` is the tables it changed: then only the drawings
    /// with a constraint that looks a value up in a table that differs are
    /// (mitcad#6715).
    pub(crate) fn follow_drafting_parameters(&mut self, before: Option<&Tables>) {
        let table = self.parameters.table();
        let tables = &self.tables;
        let follows = |d: &mitcad_drafting::space::Drafting| {
            before.is_none_or(|before| {
                mitcad_drafting::constraint::reads_table(d, &|name| {
                    before.get(name) != tables.get(name)
                })
            })
        };
        for shared in &mut self.drawings {
            let Some(followed) = shared
                .drafting
                .get()
                .filter(|d| !d.constraints.is_empty() && follows(d))
                .and_then(|d| mitcad_drafting::constraint::follow_parameters(d, table))
            else {
                continue;
            };
            if let Ok(drafting) = SharedDrawing::make_mut(shared).drafting_mut() {
                *drafting = followed;
            }
        }
    }

    /// The drawings with a dimensional constraint that reads the table
    /// `table`, or its column `column` when given, in words (mitcad#6720):
    /// `a dimensional constraint of the drawing Drawing1`, with its
    /// component when that is not the design's root (`… Drawing1 in
    /// Bracket`: each component can have a Drawing1).
    pub(super) fn drafting_table_users(&self, table: &str, column: Option<&str>) -> Vec<String> {
        self.drafting_users(&|drawing| drawing.reads_table(table, column))
    }

    /// The drawings with a dimensional constraint that reads the parameter
    /// `name`, in the same words (mitcad#6738).
    #[doc(hidden)]
    pub fn drafting_parameter_users(&self, name: &str) -> Vec<String> {
        self.drafting_users(&|drawing| drawing.constraint_reads_parameter(name))
    }

    /// Whether a drawing reads the parameter `name`, in a drawing sketch's
    /// driving dimension, a dimensional constraint (mitcad#6738) or a cut
    /// sheet's length (mitcad#7222).
    pub(super) fn drawing_reads_parameter(&self, name: &str) -> bool {
        !self.drawing_sketch_parameter_users(name).is_empty()
            || !self.drafting_parameter_users(name).is_empty()
            || !self.cut_sheet_parameter_users(name).is_empty()
    }

    /// The cut sheets with a length that reads the parameter `name`, in
    /// words (mitcad#7222): `the cut sheet CutSheet1`, with its component
    /// when that is not the design's root.
    #[doc(hidden)]
    pub fn cut_sheet_parameter_users(&self, name: &str) -> Vec<String> {
        self.cut_sheet_users(&|drawing| drawing.cut_sheet_reads_parameter(name))
    }

    /// The cut sheets with a length that reads the table `table`, or its
    /// column `column` when given, in the same words.
    pub(super) fn cut_sheet_table_users(&self, table: &str, column: Option<&str>) -> Vec<String> {
        self.cut_sheet_users(&|drawing| drawing.cut_sheet_reads_table(table, column))
    }

    fn cut_sheet_users(&self, reads: &dyn Fn(&Drawing) -> bool) -> Vec<String> {
        self.drawings
            .iter()
            .filter(|drawing| reads(drawing))
            .map(|drawing| {
                let name = &drawing.name;
                match self.component_of_use(drawing.component) {
                    Some(component) => format!("the cut sheet {name} in {component}"),
                    None => format!("the cut sheet {name}"),
                }
            })
            .collect()
    }

    /// The table `table` (`column` None) or its column renamed `new` in the
    /// cut sheets' lengths; a drawing that does not read it stays shared.
    pub(super) fn rename_table_in_cut_sheets(
        &mut self,
        table: &str,
        column: Option<&str>,
        new: &str,
    ) {
        for drawing in &mut self.drawings {
            if drawing.cut_sheet_reads_table(table, column) {
                SharedDrawing::make_mut(drawing).rename_table_in_cut_sheet(table, column, new);
            }
        }
    }

    /// The drawings with a dimensional constraint for which `reads` holds,
    /// in words.
    fn drafting_users(&self, reads: &dyn Fn(&Drawing) -> bool) -> Vec<String> {
        self.drawings
            .iter()
            .filter(|drawing| reads(drawing))
            .map(|drawing| {
                let name = &drawing.name;
                match self.component_of_use(drawing.component) {
                    Some(component) => {
                        format!("a dimensional constraint of the drawing {name} in {component}")
                    }
                    None => format!("a dimensional constraint of the drawing {name}"),
                }
            })
            .collect()
    }

    /// The table `table` (`column` None) or its column renamed `new` in the
    /// drawings' dimensional constraints (mitcad#6720); a drawing that does
    /// not read it stays shared.
    pub(super) fn rename_table_in_drafting(
        &mut self,
        table: &str,
        column: Option<&str>,
        new: &str,
    ) {
        for drawing in &mut self.drawings {
            if drawing.reads_table(table, column) {
                SharedDrawing::make_mut(drawing).rename_table(table, column, new);
            }
        }
    }

    /// The next free drawing id.
    pub(crate) fn next_drawing_uid(&self) -> DrawingUid {
        DrawingUid(self.drawings.iter().map(|d| d.uid.0).max().unwrap_or(0) + 1)
    }

    /// The next free `Drawing<n>` of a component's Drawings folder.
    pub(crate) fn next_drawing_name(&self, component: ComponentUid) -> String {
        (1..)
            .map(|n| format!("Drawing{n}"))
            .find(|name| {
                !self
                    .drawings
                    .iter()
                    .any(|d| d.component == component && d.name == *name)
            })
            .expect("a free name")
    }

    /// The drawings of components that are gone go with them.
    pub(crate) fn drop_orphan_drawings(&mut self) {
        let assembly = &self.assembly;
        self.drawings.retain(|d| assembly.exists(d.component));
    }

    /// The drawings with a drawing sketch one of whose driving dimensions
    /// reads the parameter `name`, in words (mitcad#6734).
    #[doc(hidden)]
    pub fn drawing_sketch_parameter_users(&self, name: &str) -> Vec<String> {
        self.drawing_sketch_users(&|sketch| sketch.uses_parameter(name))
    }

    /// The drawings with a drawing sketch one of whose driving dimensions
    /// reads the table `table`, or its column `column` when given, in words
    /// (mitcad#6734).
    pub(super) fn drawing_sketch_table_users(
        &self,
        table: &str,
        column: Option<&str>,
    ) -> Vec<String> {
        self.drawing_sketch_users(&|sketch| sketch.uses_table(table, column))
    }

    /// The drawings with a drawing sketch that `uses` holds for, each once:
    /// `a sketch dimension of the drawing Drawing1`, with its component
    /// when that is not the design's root (`... Drawing1 in Bracket`: each
    /// component can have a Drawing1).
    fn drawing_sketch_users(&self, uses: &dyn Fn(&ViewSketch) -> bool) -> Vec<String> {
        self.drawings
            .iter()
            .filter(|drawing| {
                drawing
                    .sheets
                    .iter()
                    .flat_map(|sheet| sheet.views.iter())
                    .flat_map(|view| view.sketches.iter())
                    .any(uses)
            })
            .map(|drawing| {
                let name = &drawing.name;
                match self.component_of_use(drawing.component) {
                    Some(component) => {
                        format!("a sketch dimension of the drawing {name} in {component}")
                    }
                    None => format!("a sketch dimension of the drawing {name}"),
                }
            })
            .collect()
    }

    /// Moves the drawings of one component into another's Drawings folder
    /// (a made component replaced by an existing one); a name the folder
    /// already has gets the next free `Drawing<n>`.
    pub(crate) fn move_drawings(&mut self, from: ComponentUid, to: ComponentUid) {
        let moving: Vec<DrawingUid> = self
            .drawings
            .iter()
            .filter(|d| d.component == from)
            .map(|d| d.uid)
            .collect();
        for uid in moving {
            let Some(i) = self.drawings.iter().position(|d| d.uid == uid) else {
                continue;
            };
            let clash = self
                .drawings
                .iter()
                .any(|d| d.component == to && d.name == self.drawings[i].name);
            let name = if clash {
                self.next_drawing_name(to)
            } else {
                self.drawings[i].name.clone()
            };
            let drawing = &mut self.drawings[i];
            drawing.component = to;
            drawing.name = name;
        }
    }

    /// The first datum letter not in use: A, B, C, … (I, O and Q left
    /// out), then AA, AB, …; neither a datum label's nor one a frame still
    /// refers to, of the model or of a drawing's views, nor one of `also`.
    pub(crate) fn next_datum_letter(&self, also: &[String]) -> Result<String, String> {
        let letters: Vec<char> = ('A'..='Z')
            .filter(|c| !matches!(c, 'I' | 'O' | 'Q'))
            .collect();
        letters
            .iter()
            .map(|c| c.to_string())
            .chain(
                letters
                    .iter()
                    .flat_map(|a| letters.iter().map(move |b| format!("{a}{b}"))),
            )
            .find(|letter| !also.contains(letter) && !self.datum_letter_used(letter))
            .ok_or_else(|| "every datum letter is in use".to_owned())
    }

    /// Whether a datum label of the model or of a drawing has this letter,
    /// or a frame refers to it.
    pub(super) fn datum_letter_used(&self, letter: &str) -> bool {
        let named = |list: Vec<String>| list.iter().any(|l| l == letter);
        self.annotations.iter().any(|a| {
            (a.kind == crate::document::MeasureKind::Datum && a.letter.as_deref() == Some(letter))
                || a.frame
                    .as_ref()
                    .is_some_and(|f| f.datums.iter().any(|l| l == letter))
        }) || self
            .drawings
            .iter()
            .any(|d| named(d.datum_letters()) || named(d.frame_datums()))
    }

    /// Whether the two states are the same, their drawings compared by
    /// pointer only, none of them read (mitcad#4828): what the undo, redo
    /// and Recompute All paths ask. Drawings held apart with the same
    /// content (a design read again) count as different here; [`PartialEq`]
    /// compares their content. Both states are as they were afterwards.
    pub(crate) fn same_with_drawings_held(&mut self, other: &mut DocState) -> bool {
        if !same_drawings(&self.drawings, &other.drawings) {
            return false;
        }
        let mine = std::mem::take(&mut self.drawings);
        let theirs = std::mem::take(&mut other.drawings);
        let same = *self == *other;
        self.drawings = mine;
        other.drawings = theirs;
        same
    }

    /// Whether a component's Drawings folder has any drawing.
    pub(crate) fn has_drawings(&self, component: ComponentUid) -> bool {
        self.drawings.iter().any(|d| d.component == component)
    }

    /// Copies the drawings of the copied components (`components`: each
    /// source component with its copy) into this state, their bodies'
    /// features and occurrences mapped; names stay unique per folder. Their
    /// dimensional constraints (mitcad#6726), texts and drawing sketches
    /// (mitcad#6731) read the parameters and tables by the names
    /// `parameters` gives them in the copy.
    ///
    /// A view of a linked design's drawing (mitcad#6487) copied within the
    /// design stays with the linked component it names: the copies of
    /// linked components are not linked. Copied from another design it
    /// names none, as its id there is another component's here, and is
    /// found by its file alone. Returned are those whose linked component
    /// was copied too (the copied drawing, the view's id in it and the
    /// component's copy), for a copy that keeps the links (Save Component
    /// as Design).
    ///
    /// The model's and the drawings' datum letters are one set
    /// (mitcad#718): a copied datum label whose letter is in use here gets
    /// the next free one, noted in `letters` (old letter to new) beside the
    /// copied annotations' (mitcad#6935), and every copied frame turns to
    /// them.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn copy_drawings(
        &mut self,
        source: &DocState,
        components: &BTreeMap<ComponentUid, ComponentUid>,
        occurrences: &HashMap<OccurrenceUid, OccurrenceUid>,
        features: &HashMap<FeatureUid, FeatureUid>,
        parameters: &CopiedParameters,
        origin: &CopySource<'_>,
        letters: &mut BTreeMap<String, String>,
    ) -> Vec<(DrawingUid, u32, ComponentUid)> {
        let mut linked_views = Vec::new();
        self.reletter_datums(source, components, letters);
        let same_document = matches!(origin, CopySource::SameDocument);
        let folder = match origin {
            CopySource::Document(folder) => *folder,
            CopySource::SameDocument | CopySource::Library { .. } => None,
        };
        let path = |p: &OccurrencePath| {
            OccurrencePath(
                p.0.iter()
                    .map(|o| occurrences.get(o).copied().unwrap_or(*o))
                    .collect(),
            )
        };
        let body = |b: BodyUid| match features.get(&b.feature) {
            Some(feature) => BodyUid::new(*feature, b.index),
            None => b,
        };
        // Annotations' edges and faces are named by the copied features.
        let text: HashMap<String, String> = features
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        let renamed = |name: String| super::copy::remap_reference(&name, &text);
        for drawing in &source.drawings {
            let Some(&component) = components.get(&drawing.component) else {
                continue;
            };
            let mut copy = drawing.clone();
            let uid = self.next_drawing_uid();
            copy.uid = uid;
            copy.component = component;
            if self
                .drawings
                .iter()
                .any(|d| d.component == component && d.name == copy.name)
            {
                copy.name = self.next_drawing_name(component);
            }
            // Every place where it names the model (mitcad#6460).
            copy.change_model_refs(|reference| {
                let ModelRef {
                    path: at,
                    body: on,
                    edge,
                    face,
                    feature,
                    hatch: _,
                } = reference;
                let place = at.get_mut();
                let copied = place.as_deref().map(path);
                let mut changed = set(place, copied);
                let copied = on.as_deref().copied().map(body);
                changed |= set(on.as_deref_mut(), copied);
                // A bend line's bend, or the sketch of a mark on a cut
                // sheet's part.
                let copied = feature.as_deref().and_then(|f| features.get(f)).copied();
                changed |= set(feature.as_deref_mut(), copied);
                let copied = edge
                    .as_deref()
                    .and_then(|e| renamed(e.to_string()).parse().ok());
                changed |= set(edge.as_deref_mut(), copied);
                let copied = face
                    .as_deref()
                    .and_then(|f| renamed(f.to_string()).parse().ok());
                changed |= set(face.as_deref_mut(), copied);
                changed
            });
            // The views of linked designs' drawings (mitcad#6487), and the
            // pages of the design it comes from (mitcad#8137), which stay
            // there: their numbers are other pages' here.
            if !same_document {
                let notes = copy.sheets.iter().flat_map(|s| &s.notes);
                if notes
                    .filter_map(|n| n.notebook_page.as_ref())
                    .any(|p| p.page != 0)
                {
                    for note in copy.sheets.iter_mut().flat_map(|s| s.notes.iter_mut()) {
                        if let Some(shown) = &mut note.notebook_page {
                            shown.page = 0;
                        }
                    }
                }
                for linked in copy.sheets.iter_mut().flat_map(|s| s.linked.iter_mut()) {
                    let named = linked.component;
                    source.detach_linked_view(linked, folder);
                    if let Some(made) = named.and_then(|c| components.get(&c)) {
                        linked_views.push((uid, linked.id, *made));
                    }
                }
            }
            // Its dimensional constraints (mitcad#6726), its texts and its
            // drawing sketches (mitcad#6731) read the copy's parameters and
            // tables.
            parameters.drawing(&mut copy);
            copy.reletter(letters, true);
            self.drawings.push(copy);
        }
        linked_views
    }

    /// Makes a linked view of this design, copied into another one, name
    /// its design by the file alone (mitcad#6487): the file its linked
    /// component links now, by its full path when this design's `folder` is
    /// known ([`DocState::record_linked_views`] then writes it as the other
    /// design's links are).
    fn detach_linked_view(&self, linked: &mut LinkedView, folder: Option<&Path>) {
        let link = linked
            .component
            .take()
            .and_then(|c| self.assembly.component(c))
            .filter(|c| c.library.is_none())
            .and_then(|c| c.link.as_ref());
        if let Some(link) = link {
            linked.source.clone_from(&link.path);
        }
        if folder.is_some() {
            let file = resolve_path(&linked.source, folder);
            linked.source = std::path::absolute(&file)
                .unwrap_or(file)
                .to_string_lossy()
                .into_owned();
        }
    }

    /// The files of the linked views of the drawings from the `first` on,
    /// copied from another design, relative to this design's folder `base`
    /// as its links' are: a file outside its project keeps its full path.
    pub(super) fn record_linked_views(&mut self, first: usize, base: Option<&Path>) {
        self.change_linked_sources(first, |source| {
            let file = Path::new(source);
            file.is_absolute()
                .then(|| recorded_link_path(source, file, base))
        });
    }

    /// Changes the files of the linked views of the drawings from the
    /// `first` on where `change` gives another; the sheets and drawings
    /// without one stay shared.
    pub(super) fn change_linked_sources(
        &mut self,
        first: usize,
        change: impl Fn(&str) -> Option<String>,
    ) {
        let other = |source: &str| change(source).filter(|new| new != source);
        let changes =
            |sheet: &DrawingSheet| sheet.linked.iter().any(|l| other(&l.source).is_some());
        for drawing in self.drawings.iter_mut().skip(first) {
            if !drawing.sheets.iter().any(|s| changes(s)) {
                continue;
            }
            for sheet in &mut SharedDrawing::make_mut(drawing).sheets {
                if !changes(sheet) {
                    continue;
                }
                for linked in &mut SharedSheet::make_mut(sheet).linked {
                    if let Some(new) = other(&linked.source) {
                        linked.source = new;
                    }
                }
            }
        }
    }

    /// The letters of their own that the datum labels in `source`'s drawings
    /// of the copied `components` get where theirs are in use here, added
    /// to `letters` ([`DocState::copy_drawings`]).
    fn reletter_datums(
        &self,
        source: &DocState,
        components: &BTreeMap<ComponentUid, ComponentUid>,
        letters: &mut BTreeMap<String, String>,
    ) {
        let coming: Vec<String> = source
            .drawings
            .iter()
            .filter(|d| components.contains_key(&d.component))
            .flat_map(|d| d.datum_letters())
            .collect();
        // Free here, and not one that comes along or was given.
        let mut taken = coming.clone();
        for letter in coming {
            if !self.datum_letter_used(&letter) {
                continue;
            }
            if let Ok(new) = self.next_datum_letter(&taken) {
                taken.push(new.clone());
                letters.insert(letter, new);
            }
        }
    }

    /// The drawings (but `except`) whose frames refer to a relettered
    /// datum (`renamed`: old letter to new), with those frames turned to
    /// the new letters and checked again (mitcad#745): each drawing's
    /// index and its new definition.
    pub(crate) fn drawings_relettered(
        &self,
        renamed: &BTreeMap<String, String>,
        except: Option<DrawingUid>,
    ) -> Result<Vec<(usize, Drawing)>, ModelError> {
        let mut out = Vec::new();
        if renamed.is_empty() {
            return Ok(out);
        }
        for (i, drawing) in self.drawings.iter().enumerate() {
            if Some(drawing.uid) == except {
                continue;
            }
            let mut changed = Drawing::clone(drawing);
            if changed.reletter(renamed, false) {
                changed.check().map_err(invalid)?;
                out.push((i, changed));
            }
        }
        Ok(out)
    }
}

impl<K: Kernel> Document<K> {
    /// The drawings, in the order they were made, each held shared
    /// (mitcad#4731; it reads as a [`Drawing`]).
    pub fn drawings(&self) -> &[SharedDrawing] {
        &self.state.drawings
    }

    /// A drawing by its id (`D1`), or by its name when one drawing has it.
    pub fn find_drawing(&self, text: &str) -> Result<&Drawing, ModelError> {
        if let Ok(uid) = text.parse::<DrawingUid>()
            && let Some(d) = self.state.drawings.iter().find(|d| d.uid == uid)
        {
            return Ok(d);
        }
        let named: Vec<&Drawing> = self
            .state
            .drawings
            .iter()
            .filter(|d| d.name == text.trim())
            .map(|d| &**d)
            .collect();
        match named.as_slice() {
            [one] => Ok(one),
            [] => Err(invalid(format!("there is no drawing “{text}”"))),
            _ => Err(invalid(format!(
                "several drawings are named “{text}”: give its id (D1, ...)"
            ))),
        }
    }

    /// The drawing (other than `except`) one of whose views has a datum
    /// label of this letter: the drawings' datum labels and the model's
    /// are one set of letters (mitcad#717).
    pub fn drawing_with_datum(&self, letter: &str, except: Option<DrawingUid>) -> Option<&Drawing> {
        self.state
            .drawings
            .iter()
            .filter(|d| Some(d.uid) != except)
            .find(|d| d.datum_letters().iter().any(|l| l == letter))
            .map(|d| &**d)
    }

    /// Every datum letter a datum label has, the model's and the
    /// drawings', each once, sorted: what a frame can refer to.
    pub fn all_datum_letters(&self) -> Vec<String> {
        let mut letters: Vec<String> = self
            .annotations()
            .iter()
            .filter(|a| a.kind == crate::document::MeasureKind::Datum)
            .filter_map(|a| a.letter.clone())
            .chain(self.state.drawings.iter().flat_map(|d| d.datum_letters()))
            .collect();
        letters.sort_by(|a, b| (a.len(), a).cmp(&(b.len(), b)));
        letters.dedup();
        letters
    }

    /// The next free name in a component's Drawings folder.
    pub fn next_drawing_name(&self, component: ComponentUid) -> String {
        self.state.next_drawing_name(component)
    }

    /// Adds a drawing to a component's Drawings folder (the root's for
    /// `C0`); an undo step `Add Drawing1` that recomputes nothing. Its id
    /// and, when it has none, its name are given here. Returns its id.
    pub fn add_drawing(&mut self, mut drawing: Drawing) -> Result<DrawingUid, ModelError> {
        self.state.editable(drawing.component)?;
        drawing.uid = self.state.next_drawing_uid();
        if drawing.name.trim().is_empty() {
            drawing.name = self.state.next_drawing_name(drawing.component);
        }
        drawing.name = drawing.name.trim().to_owned();
        // A sheet's items of an older form into its paper space
        // (mitcad#4734).
        drawing.upgrade_drafting().map_err(invalid)?;
        self.check_drawing_name(&drawing, None)?;
        drawing.check().map_err(invalid)?;
        let uid = drawing.uid;
        let label = format!("Add {}", drawing.name);
        self.apply_with(|state| {
            state.drawings.push(drawing.into());
            Ok((label, (), false))
        })?;
        Ok(uid)
    }

    /// Replaces a drawing with a changed one (its id and folder stay); an
    /// undo step under `label` unless nothing changes.
    ///
    /// The drawing held as it is (the same shared pointer) is no change,
    /// without reading it; else what changed is found part by part, and
    /// only those parts are checked again with the rules over the whole
    /// drawing ([`Drawing::check_changes`], mitcad#4731). A command hands
    /// over the drawing it cloned, whose sheets are shared pointers
    /// (mitcad#4828): the sheets it did not change are still the old
    /// drawing's pointers, so they are neither compared nor checked again
    /// (nor copied for the local sections' relink); only the sheets it
    /// changed are. The other drawings stay shared with the undo step.
    pub fn set_drawing(
        &mut self,
        uid: DrawingUid,
        label: String,
        changed: impl Into<SharedDrawing>,
    ) -> Result<(), ModelError> {
        let i = self.drawing_index(uid)?;
        let old = &self.state.drawings[i];
        self.state.editable(old.component)?;
        let mut changed = changed.into();
        if SharedDrawing::ptr_eq(&changed, old) {
            return Ok(());
        }
        let drawing = SharedDrawing::make_mut(&mut changed);
        drawing.uid = uid;
        drawing.component = old.component;
        drawing.name = drawing.name.trim().to_owned();
        // A sheet's items of an older form into its paper space, a model
        // space viewport's scale into its subject (mitcad#4734).
        drawing.upgrade_drafting().map_err(invalid)?;
        // The details of its model space views stay on what they enlarge
        // when a view's window or the drafting's unit changes
        // (mitcad#6960).
        drawing.hold_model_space_details(old);
        // Sketched local sections follow their edited drawn lines
        // (mitcad#3614).
        drawing.relink_local_sections(Some(old)).map_err(invalid)?;
        // The drawing round an external reference edited in place is
        // locked (mitcad#5215): an edit that changed or erased its entities
        // is refused in words.
        if let (Some(before), Some(after)) = (old.drafting.get(), drawing.drafting.get())
            && !std::ptr::eq(before, after)
            && mitcad_drafting::xref::edit::locked_changed(before, after)
        {
            return Err(invalid(mitcad_drafting::xref::edit::LOCKED.to_string()));
        }
        // Constraints are kept through the edit (mitcad#4753): the groups
        // of the entities it changed solved again, those on what it removed
        // gone. The command line keeps them already; this keeps them
        // through the other edits and changes nothing kept before.
        if let (Some(before), Some(after)) = (old.drafting.get(), drawing.drafting.get())
            && !std::ptr::eq(before, after)
            && !after.constraints.is_empty()
        {
            let followed = mitcad_drafting::constraint::follow(before, after);
            if !followed.is_empty() {
                let drafting = drawing.drafting_mut().map_err(invalid)?;
                mitcad_drafting::constraint::apply(drafting, followed);
            }
        }
        // Associative hatches follow the entities they were made from,
        // found by the chunks the edit changed (mitcad#4746).
        if let (Some(before), Some(after)) = (old.drafting.get(), drawing.drafting.get())
            && !std::ptr::eq(before, after)
        {
            let updates = mitcad_drafting::hatch::follow::follow(before, after);
            // Associative dimensions too (mitcad#4745).
            let dimensions = mitcad_drafting::dimension::follow::follow(before, after);
            if !updates.is_empty() || !dimensions.is_empty() {
                let drafting = drawing.drafting_mut().map_err(invalid)?;
                mitcad_drafting::hatch::follow::apply(drafting, updates);
                mitcad_drafting::hatch::follow::apply(drafting, dimensions);
            }
        }
        // Paper Size symbols measure the same on paper in every model space
        // view (mitcad#6225): a view made or its scale changed gives them a
        // representation at its scale. The model space is looked at only
        // when there is a scale it had no view of before.
        let factors = drawing.model_view_factors();
        let had = old.model_view_factors();
        if factors.iter().any(|f| {
            !had.iter()
                .any(|g| mitcad_drafting::annotation::same_factor(*f, *g))
        }) && drawing
            .drafting
            .get()
            .is_some_and(|d| d.lacks_symbol_scales(&factors))
        {
            let drafting = drawing.drafting_mut().map_err(invalid)?;
            drafting.add_symbol_scales(&factors);
        }
        let Some(changes) = changed.changes_from(old) else {
            return Ok(());
        };
        self.check_drawing_name(&changed, Some(uid))?;
        changed.check_changes(&changes).map_err(invalid)?;
        self.apply_with(|state| {
            state.drawings[i] = changed;
            Ok((label, (), false))
        })
    }

    /// Replaces a drawing with a changed one whose datum labels took new
    /// letters (`renamed`: old letter to new), as one undo step under
    /// `label`: the frames that refer to the old letters follow them, the
    /// drawing's own, the other drawings' and the model's (mitcad#745).
    pub fn set_drawing_relettered(
        &mut self,
        uid: DrawingUid,
        label: String,
        mut changed: Drawing,
        renamed: &BTreeMap<String, String>,
    ) -> Result<(), ModelError> {
        if renamed.is_empty() {
            return self.set_drawing(uid, label, changed);
        }
        let i = self.drawing_index(uid)?;
        let old = &self.state.drawings[i];
        self.state.editable(old.component)?;
        changed.uid = uid;
        changed.component = old.component;
        changed.name = changed.name.trim().to_owned();
        // Pasted model space views numbered (mitcad#6105).
        changed.number_model_space_views();
        // Views on other sheets than their parents (mitcad#6961).
        changed.link_sheets();
        changed.relink_local_sections(Some(old)).map_err(invalid)?;
        changed.reletter(renamed, false);
        self.check_drawing_name(&changed, Some(uid))?;
        if let Some(changes) = changed.changes_from(old) {
            changed.check_changes(&changes).map_err(invalid)?;
        }
        let others = self.state.drawings_relettered(renamed, Some(uid))?;
        let mut annotations = self.state.annotations.clone();
        for annotation in &mut annotations {
            if let Some(frame) = &mut annotation.frame {
                for datum in &mut frame.datums {
                    if let Some(new) = renamed.get(datum.as_str()) {
                        datum.clone_from(new);
                    }
                }
            }
        }
        for (j, annotation) in annotations.iter().enumerate() {
            if *annotation != self.state.annotations[j] {
                annotation.check().map_err(invalid)?;
            }
        }
        self.apply_with(|state| {
            state.drawings[i] = changed.into();
            for (j, drawing) in others {
                state.drawings[j] = drawing.into();
            }
            state.annotations = annotations;
            Ok((label, (), false))
        })
    }

    /// Deletes a drawing; an undo step `Delete Drawing1`.
    pub fn delete_drawing(&mut self, uid: DrawingUid) -> Result<(), ModelError> {
        let i = self.drawing_index(uid)?;
        self.state.editable(self.state.drawings[i].component)?;
        let label = format!("Delete {}", self.state.drawings[i].name);
        self.apply_with(|state| {
            state.drawings.remove(i);
            Ok((label, (), false))
        })
    }

    fn drawing_index(&self, uid: DrawingUid) -> Result<usize, ModelError> {
        self.state
            .drawings
            .iter()
            .position(|d| d.uid == uid)
            .ok_or_else(|| invalid(format!("there is no drawing {uid}")))
    }

    fn check_drawing_name(
        &self,
        drawing: &Drawing,
        own: Option<DrawingUid>,
    ) -> Result<(), ModelError> {
        if drawing.name.is_empty() {
            return Err(invalid("a drawing needs a name"));
        }
        let taken = self.state.drawings.iter().any(|d| {
            Some(d.uid) != own && d.component == drawing.component && d.name == drawing.name
        });
        if taken {
            return Err(invalid(format!(
                "{} already has a drawing {}",
                self.state.assembly.name(drawing.component),
                drawing.name
            )));
        }
        Ok(())
    }

    /// Every body placed in `component` at the timeline marker (mitcad#3649),
    /// each where an occurrence places it (a path from the component, empty
    /// for the component's own bodies), in the order the design places
    /// them, with whether the 3D view shows it: the body visible and so is
    /// every occurrence on its path below the component. None when the
    /// component is not placed in the design.
    pub fn component_placements(&self, component: ComponentUid) -> Option<Vec<Placed>> {
        let assembly = &*self.state.live_assembly();
        let prefix = assembly.paths_to(component).into_iter().next()?;
        let shown_path = |path: &[OccurrenceUid]| {
            path.iter()
                .all(|o| assembly.occurrence(*o).is_some_and(|o| o.visible))
        };
        Some(
            self.instances()
                .into_iter()
                .filter(|i| i.path.starts_with(&prefix))
                .map(|i| {
                    let path = i.path[prefix.len()..].to_vec();
                    let shown = self.body_attributes(i.body).visible && shown_path(&path);
                    Placed {
                        body: i.body,
                        path,
                        shown,
                    }
                })
                .collect(),
        )
    }

    /// The bodies of `component` that the 3D view shows at the timeline
    /// marker, as a base view placed with the whole component records them
    /// (mitcad#1293): each where an occurrence places it, a path from the
    /// component (none for the component's own bodies), in the order the
    /// design places them. A body shows when it is visible and so is every
    /// occurrence on its path below the component. None when the component
    /// is not placed in the design.
    pub fn shown_subject_bodies(&self, component: ComponentUid) -> Option<Vec<SubjectBody>> {
        Some(
            self.component_placements(component)?
                .iter()
                .filter(|p| p.shown)
                .map(Placed::subject_body)
                .collect(),
        )
    }

    /// Records as their subject what the views of a design file written
    /// before mitcad#1293 show (base views, and laid out sections, whose
    /// subject is the whole component: its bodies shown in the 3D view):
    /// the bodies shown now, so that hiding, showing or adding components
    /// no longer changes them. No undo step and no change to save: the
    /// design file is read so. Each drawing pinned leaves a note
    /// ([`Document::take_drawing_notes`]).
    pub(crate) fn pin_drawing_subjects(&mut self) {
        if !self
            .state
            .drawings
            .iter()
            .any(|d| d.has_unrecorded_subject())
        {
            return;
        }
        let mut drawings = self.state.drawings.clone();
        let mut notes = Vec::new();
        for drawing in drawings.iter_mut().filter(|d| d.has_unrecorded_subject()) {
            // A component not placed shows nothing. The whole component's
            // scope is known here (mitcad#3649): what else it holds, so that
            // a component added later makes the view out of date.
            let live = self
                .component_placements(drawing.component)
                .unwrap_or_default();
            let (bodies, scope) = review_def::recorded(&live, None);
            for view in drawing.sheets.iter_mut().flat_map(|s| s.views.iter_mut()) {
                if view.has_unrecorded_subject() {
                    view.subject = Some(Subject::Bodies {
                        bodies: bodies.clone(),
                    });
                    view.scope = Some(scope.clone());
                }
            }
            drawing.link_sheets();
            let name = if drawing.component.is_root() {
                drawing.name.clone()
            } else {
                format!(
                    "{} of {}",
                    drawing.name,
                    self.state.assembly.name(drawing.component)
                )
            };
            let shown = match bodies.len() {
                1 => "1 body".to_owned(),
                n => format!("{n} bodies"),
            };
            notes.push(format!(
                "{name} now keeps what its views showed when the design was opened ({shown}): \
                 hiding, showing or adding components no longer changes them"
            ));
        }
        self.state.drawings = drawings;
        self.drawing_notes.extend(notes);
    }

    /// The notes of the drawings pinned since they were last taken
    /// (mitcad#1293: one per drawing of a design file written before
    /// it, information for the user).
    pub fn take_drawing_notes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.drawing_notes)
    }
}

#[cfg(test)]
mod tests {
    //! The undo, redo and Recompute All paths compare the drawings by
    //! pointer (mitcad#4828).

    use super::*;
    use crate::drawing::def::DrawingSheet;
    use crate::testing::MockKernel;

    fn drawing() -> Drawing {
        Drawing {
            uid: DrawingUid(1),
            name: "Drawing1".to_owned(),
            component: ComponentUid::ROOT,
            sheets: vec![DrawingSheet::new("Sheet1").into()],
            revisions: Vec::new(),
            exported: 0,
            defaults: Default::default(),
            cut_sheet: None,
            instructions: None,
            drafting: Default::default(),
        }
    }

    #[test]
    fn states_with_their_drawings_held_compare_by_pointer() {
        let doc = Document::new(MockKernel::default());
        let mut a = doc.state().clone();
        a.drawings.push(drawing().into());
        let mut b = a.clone();
        assert!(a.same_with_drawings_held(&mut b));

        // The same content held apart (a design read again): equal by
        // content, not the same drawing held; both keep their drawings.
        b.drawings[0] = SharedDrawing::new(drawing());
        assert!(a == b);
        assert!(!a.same_with_drawings_held(&mut b));
        assert_eq!((a.drawings.len(), b.drawings.len()), (1, 1));

        // The drawings held, something else changed.
        let mut c = a.clone();
        c.marker += 1;
        assert!(!a.same_with_drawings_held(&mut c));
        assert!(SharedDrawing::ptr_eq(&a.drawings[0], &c.drawings[0]));
    }
}
