// SPDX-License-Identifier: MIT
//! What a copied component brings of the Notebook (mitcad#8137): its pages
//! with their folders, links, pins and the to-dos written on them, its Named
//! Places, and from another design the pictures and files they show.
//!
//! The To-dos page stays behind, as comments always have: it is what still
//! has to be done in the design the component is copied from. A linked
//! component has no pages here; they are read in its own design.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::kept::{CopiedItems, Part};
use crate::document::{CommentTarget, DocState};
use crate::features::OccurrencePath;
use crate::ids::{BodyUid, ComponentUid};
use crate::notebook::{
    ComponentTodo, LinkTarget, NotebookFile, Page, PageFolder, replace_todos, todo_lines,
    write_todo,
};

/// Whether a page shows or links to the file of this number and name.
fn shows_file(page: &Page, id: u32, name: &str) -> bool {
    page.text.contains(name)
        || page
            .links
            .iter()
            .any(|l| matches!(l.target, Some(LinkTarget::File(f)) if f == id))
}

impl Part<'_> {
    fn item(&self, target: &CommentTarget, known: impl Fn(&str) -> bool) -> Option<CommentTarget> {
        if let Some(name) = &target.parameter {
            return known(name).then(|| target.clone());
        }
        if target.design
            || target.cam_setup.is_some()
            || target.cam_operation.is_some()
            || target.cam_pattern.is_some()
        {
            return (self.same_document || target.design).then(|| target.clone());
        }
        let feature = target
            .feature
            .or(target.sketch)
            .or(target.body.map(|b| b.feature));
        let came = match feature {
            Some(uid) => self.features.contains_key(&uid),
            None => self
                .components
                .contains_key(&target.component.unwrap_or(ComponentUid::ROOT)),
        };
        if !came {
            return self.same_document.then(|| target.clone());
        }
        let mut copy: CommentTarget = self.names.json(target).ok()?;
        copy.component = match feature {
            Some(_) => target.component,
            None => self
                .components
                .get(&target.component.unwrap_or(ComponentUid::ROOT))
                .copied()
                .filter(|c| !c.is_root()),
        };
        if let Some(path) = &target.occurrence {
            let below = path.0.strip_prefix(self.source_path)?;
            let mut led = self.prefix.to_vec();
            for occurrence in below {
                led.push(*self.occurrences.get(occurrence)?);
            }
            copy.occurrence = (!led.is_empty()).then_some(OccurrencePath(led));
        }
        Some(copy)
    }
}

impl DocState {
    /// Copies the Notebooks of the copied components (the module says what),
    /// and notes in `items` what a copy of chosen parts may have to take out
    /// again ([`Self::drop_notebooks_of_parts_gone`]).
    pub(super) fn copy_notebook(&mut self, part: &Part<'_>, items: &mut CopiedItems) {
        let source = &part.source.notebook;
        let copied = |component: ComponentUid| {
            part.components
                .get(&component)
                .copied()
                .filter(|c| !self.assembly.is_linked(*c))
        };
        let pages: Vec<_> = source
            .pages
            .iter()
            .filter(|p| !p.todos)
            .filter_map(|p| Some((p, copied(p.component)?)))
            .collect();
        let places: Vec<_> = source
            .places
            .iter()
            .filter_map(|p| Some((p, copied(p.component)?)))
            .collect();
        let folders: Vec<PageFolder> = source
            .folders
            .iter()
            .filter_map(|f| {
                Some(PageFolder {
                    component: copied(f.component)?,
                    path: f.path.clone(),
                })
            })
            .collect();
        let hidden: Vec<ComponentUid> = source
            .hidden_pins
            .iter()
            .filter_map(|c| copied(*c))
            .collect();
        if pages.is_empty() && places.is_empty() && folders.is_empty() {
            return;
        }
        items.notebooks.extend(part.components.values());
        for folder in folders {
            if !self.notebook.folders.contains(&folder) {
                self.notebook.folders.push(folder);
            }
        }
        for component in hidden {
            if !self.notebook.hidden_pins.contains(&component) {
                self.notebook.hidden_pins.push(component);
            }
        }
        let parameters = self.parameters.clone();
        let known = |name: &str| parameters.find(name).is_some();
        // The places and pages first, so that the links find their copies.
        let mut place_ids = BTreeMap::new();
        for (place, component) in places {
            let Some(target) = part.item(&place.target, known) else {
                continue;
            };
            let mut copy = place.clone();
            copy.id = self.notebook.next_place;
            self.notebook.next_place = copy.id.saturating_add(1);
            copy.component = component;
            copy.target = target;
            copy.place = None; // found again after the command
            place_ids.insert(place.id, copy.id);
            self.notebook.places.push(copy);
        }
        let first = self.notebook.next_page;
        let page_ids: BTreeMap<u32, u32> = (first..)
            .zip(&pages)
            .map(|(new, (p, _))| (p.id, new))
            .collect();
        self.notebook.next_page = first.saturating_add(u32::try_from(pages.len()).unwrap_or(0));
        let mut todo_ids = BTreeMap::new();
        let mut file_ids = BTreeMap::new();
        if !part.same_document {
            let used = |file: &NotebookFile| {
                pages
                    .iter()
                    .any(|(p, _)| shows_file(p, file.id, &file.name))
            };
            let first = self.notebook.next_file;
            for file in source.files.iter().filter(|f| used(f)) {
                let id = self.take_notebook_file(file);
                if id >= first {
                    items.notebook_files.push(id);
                }
                file_ids.insert(file.id, id);
            }
        }
        for (page, component) in pages {
            let mut copy = (**page).clone();
            copy.id = page_ids[&page.id];
            copy.component = component;
            if page.has_todos() {
                copy.text = replace_todos(&page.text, |line| {
                    let old = part
                        .source
                        .comments
                        .iter()
                        .find(|c| Some(c.id) == line.id)?;
                    let mut todo = old.clone();
                    todo.id = self.next_comment;
                    self.next_comment = todo.id.saturating_add(1);
                    todo.target = part.item(&old.target, known).unwrap_or(CommentTarget {
                        design: true,
                        ..CommentTarget::default()
                    });
                    todo.place = None;
                    let replies = todo.replies.iter_mut().flat_map(|r| &mut r.attachments);
                    for image in todo.attachments.iter_mut().chain(replies) {
                        image.id = self.next_attachment;
                        self.next_attachment = image.id.saturating_add(1);
                    }
                    let id = todo.id;
                    todo_ids.insert(old.id, id);
                    self.comments.push(todo);
                    Some(write_todo(&line.lead, line.status, &line.text, Some(id)))
                });
            }
            self.notebook.pages.push(Arc::new(copy));
        }
        // A copied to-do about a whole component is about its copy.
        for on in &source.component_todos {
            let component = part
                .components
                .get(&on.component)
                .copied()
                .or(part.same_document.then_some(on.component));
            if let (Some(todo), Some(component)) = (todo_ids.get(&on.todo), component) {
                self.notebook.component_todos.push(ComponentTodo {
                    todo: *todo,
                    component,
                });
            }
        }
        // What the links and pins are about in the copy: its own copies, in
        // the same design else what they were about, and in another nothing.
        let same = |new: Option<u32>, old: u32| new.or(part.same_document.then_some(old));
        let follow = |target: &LinkTarget| match target {
            LinkTarget::Item(item) => part
                .item(item, known)
                .map(|i| LinkTarget::Item(Box::new(i))),
            LinkTarget::Component(c) => part
                .components
                .get(c)
                .copied()
                .or(part.same_document.then_some(*c))
                .map(LinkTarget::Component),
            LinkTarget::Place(id) => same(place_ids.get(id).copied(), *id).map(LinkTarget::Place),
            LinkTarget::Todo(id) => same(todo_ids.get(id).copied(), *id).map(LinkTarget::Todo),
            LinkTarget::Page(id) => same(page_ids.get(id).copied(), *id).map(LinkTarget::Page),
            LinkTarget::File(id) => same(file_ids.get(id).copied(), *id).map(LinkTarget::File),
            LinkTarget::Annotation(_) | LinkTarget::Drawing(_) => {
                part.same_document.then(|| target.clone())
            }
        };
        for page in &mut self.notebook.pages {
            if page.id < first {
                continue;
            }
            let page = Arc::make_mut(page);
            for link in &mut page.links {
                let followed = link.target.as_ref().and_then(follow);
                link.target = followed;
            }
            page.pin = page.pin.take().and_then(|mut pin| {
                pin.target = follow(&pin.target)?;
                pin.place = None;
                Some(pin)
            });
        }
    }

    /// After parts of a copy were taken out again (a copy of chosen parts,
    /// mitcad#4094): the Notebooks the copy brought (`items`) for components
    /// that are gone go too, with the to-dos written on their pages and the
    /// files only they show. A Named Place, a pin and a to-do's target that
    /// stay behind on a part taken out go as in a copy that never had it;
    /// `removed` are the bodies taken out by a feature. (The links break
    /// with every edit, `settle_links`.)
    pub(super) fn drop_notebooks_of_parts_gone(
        &mut self,
        items: &CopiedItems,
        removed: &BTreeSet<BodyUid>,
    ) {
        let brought: BTreeSet<ComponentUid> = items.notebooks.iter().copied().collect();
        let gone: BTreeSet<ComponentUid> = brought
            .iter()
            .copied()
            .filter(|c| !self.assembly.exists(*c))
            .collect();
        let there = |item: &CommentTarget| {
            let feature = item
                .feature
                .or(item.sketch)
                .or(item.body.map(|b| b.feature));
            let owner = match feature {
                Some(uid) => self.entry(uid).is_some(),
                None => item.component.is_none_or(|c| self.assembly.exists(c)),
            };
            owner
                && item.body.is_none_or(|b| !removed.contains(&b))
                && item.occurrence.as_ref().is_none_or(|path| {
                    path.0
                        .iter()
                        .all(|o| self.assembly.occurrence(*o).is_some())
                })
        };
        let mut todos_gone = BTreeSet::new();
        let mut todos_kept = BTreeSet::new();
        let mut unpinned = BTreeSet::new();
        for page in &self.notebook.pages {
            if !brought.contains(&page.component) {
                continue;
            }
            let page_gone = gone.contains(&page.component);
            if page.has_todos() {
                let ids = todo_lines(&page.text).into_iter().filter_map(|l| l.id);
                if page_gone {
                    todos_gone.extend(ids);
                } else {
                    todos_kept.extend(ids);
                }
            }
            let pinned = page.pin.as_ref().is_none_or(|pin| match &pin.target {
                LinkTarget::Item(item) => there(item),
                LinkTarget::Component(c) => self.assembly.exists(*c),
                _ => true,
            });
            if !page_gone && !pinned {
                unpinned.insert(page.id);
            }
        }
        let places_gone: BTreeSet<u32> = self
            .notebook
            .places
            .iter()
            .filter(|p| brought.contains(&p.component))
            .filter(|p| gone.contains(&p.component) || !there(&p.target))
            .map(|p| p.id)
            .collect();
        let untied: BTreeSet<u32> = self
            .comments
            .iter()
            .filter(|c| todos_kept.contains(&c.id) && !there(&c.target))
            .map(|c| c.id)
            .collect();

        self.comments.retain(|c| !todos_gone.contains(&c.id));
        for todo in &mut self.comments {
            if untied.contains(&todo.id) {
                todo.target = CommentTarget {
                    design: true,
                    ..CommentTarget::default()
                };
                todo.place = None;
                todo.orphaned = false;
            }
        }
        let notebook = &mut self.notebook;
        notebook.pages.retain(|p| !gone.contains(&p.component));
        for page in &mut notebook.pages {
            if unpinned.contains(&page.id) {
                Arc::make_mut(page).pin = None;
            }
        }
        notebook.places.retain(|p| !places_gone.contains(&p.id));
        notebook.folders.retain(|f| !gone.contains(&f.component));
        notebook.hidden_pins.retain(|c| !gone.contains(c));
        notebook
            .component_todos
            .retain(|t| !gone.contains(&t.component) && !todos_gone.contains(&t.todo));
        let pages = &notebook.pages;
        notebook.files.retain(|file| {
            !items.notebook_files.contains(&file.id)
                || pages.iter().any(|p| shows_file(p, file.id, &file.name))
        });
    }

    /// Another design's file of a page, under a free name; the one this
    /// design has when it is the same. Its number here.
    fn take_notebook_file(&mut self, file: &NotebookFile) -> u32 {
        let same =
            |f: &&Arc<NotebookFile>| f.name == file.name && f.data.sha256() == file.data.sha256();
        if let Some(there) = self.notebook.files.iter().find(same) {
            return there.id;
        }
        let id = self.notebook.next_file;
        self.notebook.next_file = id.saturating_add(1);
        let name = self.notebook.free_file_name(&file.name);
        self.notebook.files.push(Arc::new(NotebookFile {
            id,
            name,
            data: file.data.clone(),
        }));
        id
    }
}
