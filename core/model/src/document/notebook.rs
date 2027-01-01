// SPDX-License-Identifier: MIT
//! The Notebook in a design (mitcad#8137, `crate::notebook`): its pages'
//! commands, and what keeps the pages and the rest of the design together.
//!
//! **A line and its record never disagree.** A to-do's text and state are on
//! its page's line, everything else (target, author, resolution, replies,
//! images) in its record among the comments, which has the text and the state
//! too, so that a version without pages reads whole comments. A command on a
//! comment changes the record, and the line follows in the same undo step
//! ([`DocState::lines_follow_comments`]); an edit of a page changes the line,
//! and the record follows ([`DocState::todos_follow_page`]). Undo and redo
//! take back states that agree.
//!
//! A comment that no page names has a line on a To-dos page: this is how a
//! design from before the Notebook is taken over when it is read. A Notebook
//! that is only that is not written, so that such a design stays as it was.
//!
//! **Links** keep their target beside the text, one entry for each link, and
//! are known again after an edit by their place in it ([`tie_links`]).
//! After every edit ([`DocState::settle_links`]) a link's name becomes the one
//! its item has now, and a link whose item is gone is broken for good: an item
//! made later under the name is another one. A name that several items have is
//! never guessed.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::Arc;

use super::comments::now;
use super::physical_decimals::ValueStyle;
use super::{
    AttachmentSource, COMMENT_USER, Comment, CommentReply, CommentStatus, CommentTarget, DocState,
    Document, ModelError, invalid,
};
use crate::appearance::{ImageData, image_format};
use crate::datum::Vec3;
use crate::drawing::DecimalSeparator;
use crate::drawing::annotate_def::SheetNote;
use crate::ids::{BodyUid, ComponentUid};
use crate::kernel::Kernel;
use crate::notebook::{
    AnnotationMark, AnnotationShows, ComponentTodo, Kept, LinkTarget, MAX_NOTEBOOK_FILE,
    MAX_NOTEBOOK_NAME, MAX_NOTEBOOK_PICTURE, MAX_PAGE_TEXT, NamedPlace, Notebook, NotebookFile,
    Page, PageFolder, PageLink, PagePin, PinShows, TODOS_PAGE, is_picture, kept_links, link_texts,
    notebook_number, rename_links, renamed_headings, replace_todos, todo_lines, todo_text,
    unmarked, write_todo,
};

/// How many cut records are kept for a paste.
const MAX_CUT: usize = 200;

/// Something a link can be about, as the `[[` list offers it.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkItem {
    pub target: LinkTarget,
    pub name: String,
    /// The component it belongs to; its own parent's for a component is not
    /// told: the root.
    pub component: ComponentUid,
    /// `component`, `body`, `feature`, `parameter`, `annotation`, `place`,
    /// `todo`, `page`, `drawing` or `file`.
    pub kind: &'static str,
}

/// What a page is given: its text, the targets chosen for links of it, and
/// the pictures and files that come with it, all in one undo step.
#[derive(Debug, Clone, Copy, Default)]
pub struct PageContent<'a> {
    pub text: &'a str,
    pub links: &'a [ChosenLink],
    pub files: &'a [NewFile],
    /// The text was written without its to-dos' markers, which were put back
    /// by the to-dos' words.
    pub unmarked: bool,
}

/// A picture or another file to keep with the pages.
#[derive(Debug, Clone)]
pub struct NewFile {
    /// Its name without a folder.
    pub name: String,
    pub bytes: Vec<u8>,
}

/// A page read from a folder ([`Document::import_pages`]).
#[derive(Debug, Clone)]
pub struct ImportedPage {
    pub name: String,
    pub component: ComponentUid,
    pub folder: String,
    /// It becomes the component's To-dos page where there is none.
    pub todos_page: bool,
    pub text: String,
    /// What was said about each checkbox of the text, in their order.
    pub todos: Vec<ImportedTodo>,
}

/// What a folder says of a to-do beside its line.
#[derive(Debug, Clone, Default)]
pub struct ImportedTodo {
    /// Each reply's author and text.
    pub replies: Vec<(String, String)>,
    /// Who did it, and what was done.
    pub resolution: Option<(String, String)>,
    pub images: Vec<NewFile>,
}

/// A linked design's pages ([`Document::linked_notebook`]).
#[derive(Debug, Clone)]
pub struct LinkedNotebook {
    /// The linked file, as the link names it.
    pub path: String,
    pub pages: Vec<LinkedPage>,
    pub files: Vec<Arc<NotebookFile>>,
}

#[derive(Debug, Clone)]
pub struct LinkedPage {
    pub page: Arc<Page>,
    /// Its component's name there; none for the linked design itself.
    pub component: Option<String>,
    /// The value of each link of the page that is a parameter's.
    pub values: Vec<Option<String>>,
}

/// The author of what an import brings: nobody of this design wrote it.
const IMPORT_AUTHOR: &str = "Import";

/// Who writes on a page.
#[derive(Debug, Clone, Copy)]
pub struct PageAuthor<'a> {
    /// [`COMMENT_USER`] when none; an assistant's client by its name.
    pub name: Option<&'a str>,
    /// Whether an assistant may mark a to-do done; else its `[x]` is To
    /// check. The user always may.
    pub may_resolve: bool,
}

impl PageAuthor<'_> {
    fn text(&self) -> &str {
        self.name
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .unwrap_or(COMMENT_USER)
    }

    fn is_user(&self) -> bool {
        self.text() == COMMENT_USER
    }
}

/// A name a command gives, on one line; why it is none.
fn name_of(name: &str, what: &str) -> Result<String, ModelError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(invalid(format!("{what} needs a name")));
    }
    if name.chars().count() > MAX_NOTEBOOK_NAME {
        return Err(invalid(format!(
            "the name is longer than {MAX_NOTEBOOK_NAME} characters"
        )));
    }
    if name.chars().any(|c| c.is_control() || "[]|".contains(c)) {
        return Err(invalid(
            "a name in the Notebook has no line breaks, square brackets or vertical bars",
        ));
    }
    Ok(name.to_owned())
}

/// A folder's path: its names, each trimmed, with `/` between them.
fn folder_of(path: &str) -> Result<String, ModelError> {
    let parts = path
        .split('/')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| {
            if p == "." || p == ".." {
                return Err(invalid("a folder has a name of its own"));
            }
            name_of(p, "a folder")
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(parts.join("/"))
}

/// Whether `path` is `folder` or in it.
fn within(path: &str, folder: &str) -> bool {
    path == folder
        || path
            .strip_prefix(folder)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// What a link is about, as an edit says where the name does not alone.
#[derive(Debug, Clone, PartialEq)]
pub struct ChosenLink {
    pub name: String,
    pub target: LinkTarget,
    /// The line of the new text it was chosen for, from 0, and there a place
    /// in the link's name, in UTF-16 units: which of the links of the name is
    /// meant. Without a line it is told by which of them have no target yet.
    pub line: Option<usize>,
    pub column: Option<usize>,
}

/// A page before an edit, whose links those of its new text may be.
#[derive(Clone, Copy, Default)]
struct PageBefore<'a> {
    text: &'a str,
    links: &'a [PageLink],
    /// The edit gave its text without the to-dos' markers, which were put
    /// back by the to-dos' words: they do not tell which line is which.
    unmarked: bool,
    /// The links of each to-do on the line it had until now, for one that
    /// comes from another page ([`todo_links`]).
    moved: Option<&'a BTreeMap<u32, Vec<PageLink>>>,
}

/// How a link got the target it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tie {
    /// It was chosen for this link, or the link had it before.
    Told,
    /// The link is new, or its target is gone or was never found.
    Open,
    /// It may be one of several links that were there before.
    Unsure,
}

/// The links of each to-do of a page, by its number.
fn todo_links(text: &str, links: &[PageLink]) -> BTreeMap<u32, Vec<PageLink>> {
    let mut found = BTreeMap::new();
    if links.is_empty() {
        return found;
    }
    for (id, range) in links_of_todos(text) {
        if let Some(own) = links.get(range).filter(|own| !own.is_empty()) {
            found.insert(id, own.to_vec());
        }
    }
    found
}

/// Which links of a text each of its to-dos with a number has.
fn links_of_todos(text: &str) -> Vec<(u32, Range<usize>)> {
    let lines = link_lines(text);
    todo_lines(text)
        .iter()
        .filter_map(|todo| {
            let first = lines.partition_point(|line| *line < todo.line);
            let end = lines.partition_point(|line| *line < todo.line + todo.lines);
            Some((todo.id?, first..end))
        })
        .collect()
}

/// The line of each link of a text, from 0.
fn link_lines(text: &str) -> Vec<usize> {
    let (mut line, mut at) = (0, 0);
    link_texts(text)
        .iter()
        .map(|link| {
            line += text[at..link.start].matches('\n').count();
            at = link.start;
            line
        })
        .collect()
}

/// The targets that `given` chooses for links it says the place of, by the
/// links' numbers. A place without a link of the name says nothing.
fn chosen_places(text: &str, given: &[ChosenLink]) -> BTreeMap<usize, LinkTarget> {
    let mut chosen = BTreeMap::new();
    if given.iter().all(|g| g.line.is_none()) {
        return chosen;
    }
    let lines = link_lines(text);
    for (i, (link, line)) in link_texts(text).iter().zip(lines).enumerate() {
        let start = text[..link.start].rfind('\n').map_or(0, |at| at + 1);
        let units = |at: usize| text[start..at].encode_utf16().count();
        let here = given.iter().rfind(|g| {
            g.line == Some(line)
                && g.name == link.name(text)
                && g.column
                    .is_none_or(|c| (units(link.start)..=units(link.end)).contains(&c))
        });
        if let Some(choice) = here {
            chosen.insert(i, choice.target.clone());
        }
    }
    chosen
}

/// The entries of `page`'s links as its text has them now. A link has the
/// target that was `chosen` for it, else the one it had before, known by its
/// place in the text ([`kept_links`]), and a new one the only item that has
/// its name. Where it cannot be told, it has none. Tells how each was tied.
fn tie_links(
    page: &mut Page,
    before: &PageBefore<'_>,
    chosen: &BTreeMap<usize, LinkTarget>,
    find: &dyn Fn(&str, ComponentUid) -> Vec<LinkTarget>,
) -> Vec<Tie> {
    let names: Vec<String> = link_texts(&page.text)
        .iter()
        .map(|l| l.name(&page.text).to_owned())
        .collect();
    let numbers: BTreeSet<usize> = chosen.keys().copied().collect();
    let mut kept = if before.unmarked {
        let (was, is) = (unmarked(before.text), unmarked(&page.text));
        kept_links(&was, before.links, &is, &numbers)
    } else {
        kept_links(before.text, before.links, &page.text, &numbers)
    };
    if let Some(moved) = before.moved.filter(|m| !m.is_empty()) {
        for (id, range) in links_of_todos(&page.text) {
            let Some(own) = moved.get(&id) else { continue };
            let same = own.iter().map(|l| &l.name).eq(&names[range.clone()]);
            for (i, link) in range.zip(own).filter(|_| same) {
                if !matches!(kept[i], Kept::Is(_)) {
                    kept[i] = Kept::Is(link);
                }
            }
        }
    }
    // What a new link of the name is about: the one item that has it, or
    // where none has (a face), what every link of the name was about.
    let new = |name: &str| {
        let mut found = find(name, page.component);
        if found.is_empty() {
            let mut same = before.links.iter().filter(|l| l.name == name);
            let first = same.next()?;
            let alike = !first.broken && same.all(|l| l == first);
            return first.target.clone().filter(|_| alike);
        }
        (found.len() == 1).then(|| found.remove(0))
    };
    let (mut links, mut ties) = (Vec::new(), Vec::new());
    for (i, (name, kept)) in names.into_iter().zip(kept).enumerate() {
        let (target, broken, tie) = if let Some(target) = chosen.get(&i) {
            (Some(target.clone()), false, Tie::Told)
        } else {
            match kept {
                Kept::Is(link) if link.target.is_some() => {
                    let tie = if link.broken { Tie::Open } else { Tie::Told };
                    (link.target.clone(), link.broken, tie)
                }
                Kept::Is(_) | Kept::New => (new(&name), false, Tie::Open),
                Kept::Unsure { of, new: perhaps } => {
                    let gone = of.iter().find(|l| l.broken);
                    let mut may: Vec<Option<LinkTarget>> = of
                        .iter()
                        .map(|l| l.target.clone().or_else(|| new(&name)))
                        .collect();
                    if perhaps {
                        may.push(new(&name));
                    }
                    if let Some(gone) = gone {
                        // Broken until the user says what it is about.
                        (gone.target.clone(), true, Tie::Unsure)
                    } else if may.iter().all(|t| *t == may[0]) {
                        let target = may.swap_remove(0);
                        let tie = target.as_ref().map_or(Tie::Open, |_| Tie::Told);
                        (target, false, tie)
                    } else {
                        (None, false, Tie::Unsure)
                    }
                }
            }
        };
        links.push(PageLink {
            name,
            target,
            broken,
        });
        ties.push(tie);
    }
    page.links = links;
    ties
}

/// Gives the targets of `given` that say no place to the links they can only
/// be for: as many as the links of the name, in their order; one, to the only
/// link or to those without a target. An error where it cannot be told.
fn give_targets(
    links: &mut [PageLink],
    ties: &[Tie],
    given: &[ChosenLink],
    placed: &BTreeMap<usize, LinkTarget>,
) -> Result<(), ModelError> {
    let mut by_name: BTreeMap<&str, Vec<&LinkTarget>> = BTreeMap::new();
    for g in given.iter().filter(|g| g.line.is_none()) {
        by_name.entry(&g.name).or_default().push(&g.target);
    }
    for (name, targets) in by_name {
        let of_name: Vec<usize> = (0..links.len())
            .filter(|i| links[*i].name == name && !placed.contains_key(i))
            .collect();
        let with = |tie: Tie| -> Vec<usize> {
            let mut some = of_name.clone();
            some.retain(|i| ties[*i] == tie);
            some
        };
        let (open, unsure) = (with(Tie::Open), with(Tie::Unsure));
        let one = targets.iter().all(|t| *t == targets[0]);
        let all = of_name.len() == targets.len() || one && of_name.len() == 1;
        let to = if all || of_name.is_empty() {
            of_name
        } else if one && !open.is_empty() {
            open
        } else if one
            && of_name
                .iter()
                .all(|i| links[*i].target.as_ref() == Some(targets[0]))
        {
            continue; // they have it already
        } else if !one && unsure.is_empty() && open.len() == targets.len() {
            open
        } else {
            return Err(invalid(format!(
                "the page has several links {name}: say with line and column which one a target is for"
            )));
        };
        for (n, i) in to.into_iter().enumerate() {
            let target = if one { targets[0] } else { targets[n] };
            links[i].target = Some(target.clone());
            links[i].broken = false;
        }
    }
    Ok(())
}

/// [`tie_links`] with the targets an edit gives.
fn tie_given(
    page: &mut Page,
    before: &PageBefore<'_>,
    given: &[ChosenLink],
    find: &dyn Fn(&str, ComponentUid) -> Vec<LinkTarget>,
) -> Result<(), ModelError> {
    let placed = chosen_places(&page.text, given);
    let ties = tie_links(page, before, &placed, find);
    give_targets(&mut page.links, &ties, given, &placed)
}

impl Notebook {
    /// The page of this number.
    pub fn page(&self, id: u32) -> Option<&Page> {
        self.pages.iter().find(|p| p.id == id).map(|p| &**p)
    }

    /// The page and the line (from 0) of a to-do.
    pub fn line_of(&self, todo: u32) -> Option<(&Page, usize)> {
        self.pages.iter().filter(|p| p.has_todos()).find_map(|p| {
            todo_lines(&p.text)
                .iter()
                .find(|l| l.id == Some(todo))
                .map(|l| (&**p, l.line))
        })
    }

    /// The To-dos page of `component`, made when there is none.
    fn todos_page(&mut self, component: ComponentUid) -> &mut Page {
        let at = match self
            .pages
            .iter()
            .position(|p| p.todos && p.component == component)
        {
            Some(at) => at,
            None => {
                let page = Page {
                    id: self.next_page,
                    name: self.free_page_name(TODOS_PAGE, component, "", None),
                    component,
                    folder: String::new(),
                    todos: true,
                    text: String::new(),
                    links: Vec::new(),
                    pin: None,
                };
                self.next_page = self.next_page.saturating_add(1);
                let at = self
                    .pages
                    .iter()
                    .position(|p| p.component == component)
                    .unwrap_or(self.pages.len());
                self.pages.insert(at, Arc::new(page));
                at
            }
        };
        Arc::make_mut(&mut self.pages[at])
    }

    /// `name`, or with a number where the folder has a page of the name.
    fn free_page_name(
        &self,
        name: &str,
        component: ComponentUid,
        folder: &str,
        but: Option<u32>,
    ) -> String {
        let taken = |name: &str| {
            self.pages.iter().any(|p| {
                p.component == component
                    && p.folder == folder
                    && Some(p.id) != but
                    && p.name.to_lowercase() == name.to_lowercase()
            })
        };
        if !taken(name) {
            return name.to_owned();
        }
        (2_u32..)
            .map(|n| format!("{name} {n}"))
            .find(|n| !taken(n))
            .unwrap_or_else(|| name.to_owned())
    }

    /// `name`, or with a number before its extension where a file has it.
    pub(crate) fn free_file_name(&self, name: &str) -> String {
        let taken = |name: &str| {
            self.files
                .iter()
                .any(|f| f.name.to_lowercase() == name.to_lowercase())
        };
        if !taken(name) {
            return name.to_owned();
        }
        let (stem, extension) = match name.rfind('.').filter(|at| *at > 0) {
            Some(at) => name.split_at(at),
            None => (name, ""),
        };
        (2_u32..)
            .map(|n| format!("{stem} {n}{extension}"))
            .find(|n| !taken(n))
            .unwrap_or_else(|| name.to_owned())
    }

    /// Makes the folder and those it is in, where they are not there.
    fn add_folder(&mut self, component: ComponentUid, path: &str) {
        let mut whole = String::new();
        for part in path.split('/').filter(|p| !p.is_empty()) {
            if !whole.is_empty() {
                whole.push('/');
            }
            whole.push_str(part);
            let folder = PageFolder {
                component,
                path: whole.clone(),
            };
            if !self.folders.contains(&folder) {
                self.folders.push(folder);
            }
        }
    }

    /// Every target kept by a reference into the model: pins, links and
    /// Named Places, for what follows a moved or renamed item.
    pub(crate) fn targets_mut(&mut self) -> impl Iterator<Item = &mut CommentTarget> {
        let pages = self.pages.iter_mut().filter(|p| {
            matches!(
                p.pin,
                Some(PagePin {
                    target: LinkTarget::Item(_),
                    ..
                })
            ) || p
                .links
                .iter()
                .any(|l| matches!(l.target, Some(LinkTarget::Item(_))))
        });
        pages
            .flat_map(|page| {
                let page = Arc::make_mut(page);
                let pin = page.pin.as_mut().map(|p| &mut p.target);
                pin.into_iter()
                    .chain(page.links.iter_mut().filter_map(|l| l.target.as_mut()))
            })
            .filter_map(|target| match target {
                LinkTarget::Item(item) => Some(&mut **item),
                _ => None,
            })
            .chain(self.places.iter_mut().map(|p| &mut p.target))
    }
}

impl DocState {
    /// The component whose To-dos page takes a to-do on `target`: the one the
    /// thing belongs to. The root for what is no component's, for a linked
    /// design's component, which is not changed here, and for one copy of a
    /// component placed more than once.
    pub(crate) fn todo_home(&self, target: &CommentTarget) -> ComponentUid {
        let feature = target
            .feature
            .or(target.sketch)
            .or(target.body.map(|b| b.feature));
        let component = match feature {
            Some(uid) => self.entry(uid).map(|f| f.component),
            None => target.component,
        }
        .unwrap_or(ComponentUid::ROOT);
        if component.is_root() || self.assembly.is_linked(component) {
            return ComponentUid::ROOT;
        }
        let one_copy = target.occurrence.is_some()
            && self.assembly.occurrences_of(component).take(2).count() > 1;
        if one_copy {
            ComponentUid::ROOT
        } else {
            component
        }
    }

    /// The lines follow the comments after a command on them: a line takes
    /// its record's text and state and goes with it, and a comment without a
    /// line gets one on the To-dos page of the component `home` gives. The
    /// links of a line that is written anew are tied as an edit of its page
    /// ties them, among the design's items when `bodies` has the names bodies
    /// are shown with; a line that comes from another page has the links it
    /// had there (`moved`, [`todo_links`]).
    pub(crate) fn lines_follow_comments(
        &mut self,
        home: impl Fn(&Self, &Comment) -> ComponentUid,
        bodies: Option<&BTreeMap<BodyUid, String>>,
        moved: &BTreeMap<u32, Vec<PageLink>>,
    ) {
        if self.comments.is_empty() && self.notebook.pages.is_empty() {
            return;
        }
        let comments: BTreeMap<u32, &Comment> = self.comments.iter().map(|c| (c.id, c)).collect();
        let mut seen = BTreeSet::new();
        // The text and the links until now of each page that changes.
        let mut before: BTreeMap<u32, (String, Vec<PageLink>)> = BTreeMap::new();
        for page in &mut self.notebook.pages {
            if !page.has_todos() {
                continue;
            }
            let text = replace_todos(&page.text, |line| {
                let id = line.id?;
                let Some(comment) = comments.get(&id) else {
                    return Some(String::new()); // deleted
                };
                if !seen.insert(id) {
                    return Some(write_todo(&line.lead, line.status, &line.text, None));
                }
                let same = comment.status == line.status && todo_text(&comment.text) == line.text;
                (!same).then(|| write_todo(&line.lead, comment.status, &comment.text, Some(id)))
            });
            if text != page.text {
                let page = Arc::make_mut(page);
                let was = std::mem::replace(&mut page.text, text);
                before.insert(page.id, (was, std::mem::take(&mut page.links)));
            }
        }
        let missing: Vec<(ComponentUid, String)> = self
            .comments
            .iter()
            .filter(|c| !seen.contains(&c.id))
            .map(|c| {
                let line = write_todo("- ", c.status, &c.text, Some(c.id));
                (home(self, c), line)
            })
            .collect();
        for (component, line) in missing {
            let page = self.notebook.todos_page(component);
            before
                .entry(page.id)
                .or_insert_with(|| (page.text.clone(), std::mem::take(&mut page.links)));
            if !page.text.is_empty() && !page.text.ends_with('\n') {
                page.text.push('\n');
            }
            page.text.push_str(&line);
        }
        let comments: BTreeSet<u32> = self.comments.iter().map(|c| c.id).collect();
        self.notebook
            .component_todos
            .retain(|t| comments.contains(&t.todo));
        // Last, when every page and to-do is there to be linked to.
        before.retain(|id, _| {
            let page = self.notebook.page(*id);
            page.is_some_and(|p| !link_texts(&p.text).is_empty())
        });
        if before.is_empty() {
            return;
        }
        let items = bodies.map_or_else(Vec::new, |bodies| self.link_items(bodies));
        for (id, (text, links)) in &before {
            let before = PageBefore {
                text,
                links,
                moved: Some(moved),
                ..PageBefore::default()
            };
            self.tie_page(*id, &before, &items);
        }
    }

    /// [`Self::lines_follow_comments`] after a command on a comment.
    pub(crate) fn comments_changed(&mut self, bodies: &BTreeMap<BodyUid, String>) {
        self.lines_follow_comments(Self::comment_home, Some(bodies), &BTreeMap::new());
    }

    /// The comments follow page `at` after an edit of its text (`before` is
    /// the text until now, `links` its links): a checkbox without a record gets one, a record
    /// takes its line's text and state, and one whose line is gone goes with
    /// it when the user edits, and to the To-dos page when an assistant does.
    fn todos_follow_page(
        &mut self,
        at: usize,
        before: &str,
        links: &[PageLink],
        author: PageAuthor<'_>,
    ) -> Result<(), ModelError> {
        let page = &self.notebook.pages[at];
        let mut taken: BTreeSet<u32> = self
            .notebook
            .pages
            .iter()
            .enumerate()
            .filter(|(i, p)| *i != at && p.has_todos())
            .flat_map(|(_, p)| todo_lines(&p.text))
            .filter_map(|l| l.id)
            .collect();
        let has_todos = page.has_todos();
        let text = page.text.clone();
        let mut full = false;
        let mut comments = std::mem::take(&mut self.comments);
        let mut next = self.next_comment;
        let mut cut = std::mem::take(&mut self.notebook.cut);
        let written = replace_todos(&text, |line| {
            if !has_todos || line.text.is_empty() {
                // A plain checkbox: no marker stays behind.
                return line
                    .id
                    .map(|_| write_todo(&line.lead, line.status, &line.text, None));
            }
            let known = line.id.filter(|id| !taken.contains(id));
            let found = known.and_then(|id| comments.iter().position(|c| c.id == id));
            let i = found.or_else(|| {
                // Its line was cut elsewhere: the record comes back with it.
                let i = known.and_then(|id| cut.iter().position(|c| c.id == id))?;
                comments.push(cut.remove(i));
                Some(comments.len() - 1)
            });
            let fresh = i.is_none();
            let i = i.unwrap_or_else(|| {
                full |= next == u32::MAX;
                comments.push(Comment {
                    id: next,
                    text: line.text.clone(),
                    target: CommentTarget {
                        design: true,
                        ..CommentTarget::default()
                    },
                    status: CommentStatus::Open,
                    orphaned: false,
                    author: author.text().to_owned(),
                    resolution: None,
                    addressed_by: None,
                    replies: Vec::new(),
                    created: now(),
                    place: None,
                    last_name: None,
                    attachments: Vec::new(),
                });
                next = next.saturating_add(1);
                comments.len() - 1
            });
            let comment = &mut comments[i];
            taken.insert(comment.id);
            if todo_text(&comment.text) != line.text {
                comment.text.clone_from(&line.text);
            }
            // An assistant's done is to check, unless the user lets it be.
            let status = if line.status == CommentStatus::Resolved
                && comment.status != CommentStatus::Resolved
                && !author.is_user()
                && !author.may_resolve
            {
                CommentStatus::Addressed
            } else {
                line.status
            };
            if status == CommentStatus::Addressed && comment.status != status {
                comment.addressed_by = Some(author.text().to_owned());
            }
            comment.status = status;
            (fresh || status != line.status || line.id != Some(comment.id))
                .then(|| write_todo(&line.lead, status, &line.text, Some(comment.id)))
        });
        if has_todos && author.is_user() {
            for id in todo_lines(before).iter().filter_map(|l| l.id) {
                if !taken.contains(&id)
                    && let Some(i) = comments.iter().position(|c| c.id == id)
                {
                    cut.push(comments.remove(i));
                }
            }
            let over = cut.len().saturating_sub(MAX_CUT);
            cut.drain(..over);
        }
        self.comments = comments;
        self.next_comment = next;
        self.notebook.cut = cut;
        if full {
            return Err(invalid("no comment ids are left"));
        }
        if written != text {
            Arc::make_mut(&mut self.notebook.pages[at]).text = written;
        }
        // What an assistant left out, and the to-dos of a page that has none
        // any more, stand on the To-dos page of the page's component.
        let component = self.notebook.pages[at].component;
        self.lines_follow_comments(|_, _| component, None, &todo_links(before, links));
        Ok(())
    }

    /// The name and the component of what a link is about now; none when it
    /// is deleted. `bodies` has the names bodies are shown with.
    pub(crate) fn link_name(
        &self,
        target: &LinkTarget,
        bodies: &BTreeMap<BodyUid, String>,
    ) -> LinkNow {
        let here = |component: ComponentUid, name: &str| LinkNow::Named(component, name.to_owned());
        let found = match target {
            LinkTarget::Component(uid) => self
                .assembly
                .component(*uid)
                .map(|c| here(ComponentUid::ROOT, &c.name)),
            LinkTarget::Annotation(number) => self
                .annotations
                .iter()
                .find(|a| a.number == *number)
                .map(|a| here(ComponentUid::ROOT, &a.name)),
            LinkTarget::Place(id) => self
                .notebook
                .places
                .iter()
                .find(|p| p.id == *id)
                .map(|p| here(p.component, &p.name)),
            LinkTarget::Todo(id) => self
                .comments
                .iter()
                .find(|c| c.id == *id)
                .map(|c| here(ComponentUid::ROOT, &todo_name(c.id))),
            LinkTarget::Page(id) => self.notebook.page(*id).map(|p| here(p.component, &p.name)),
            LinkTarget::File(id) => self
                .notebook
                .files
                .iter()
                .find(|f| f.id == *id)
                .map(|f| here(ComponentUid::ROOT, &f.name)),
            LinkTarget::Drawing(uid) => self
                .drawings
                .iter()
                .find(|d| d.uid == *uid)
                .map(|d| here(d.component, &d.name)),
            LinkTarget::Item(item) => {
                if let Some(name) = &item.parameter {
                    self.parameters
                        .find(name)
                        .map(|_| here(ComponentUid::ROOT, name))
                } else if let Some(uid) = item.feature {
                    self.entry(uid).map(|f| here(f.component, &f.name))
                } else if let Some(body) = item
                    .body
                    .filter(|_| item.face.is_none() && item.edge.is_none() && item.vertex.is_none())
                {
                    // A body is there while its feature is: behind the marker
                    // it only has no name to show.
                    self.entry(body.feature).map(|f| match bodies.get(&body) {
                        Some(name) => here(f.component, name),
                        None => LinkNow::There,
                    })
                } else if let Some(sketch) = item.sketch {
                    self.entry(sketch).map(|_| LinkNow::There)
                } else if let Some(body) = item.body {
                    self.entry(body.feature).map(|_| LinkNow::There)
                } else {
                    Some(LinkNow::There)
                }
            }
        };
        found.unwrap_or(LinkNow::Gone)
    }

    /// Every link's name becomes the one its item has now, and a link whose
    /// item is gone is broken. Run on every edit, in its undo step.
    pub(crate) fn settle_links(&mut self, bodies: impl Fn(&Self) -> BTreeMap<BodyUid, String>) {
        if self.notebook.pages.iter().all(|p| p.links.is_empty()) {
            return;
        }
        let bodies = bodies(self);
        let mut changed: Vec<(usize, Page)> = Vec::new();
        for (at, page) in self.notebook.pages.iter().enumerate() {
            let mut names: BTreeMap<usize, String> = BTreeMap::new();
            let mut broken = Vec::new();
            for (i, link) in page.links.iter().enumerate() {
                let Some(target) = link.target.as_ref().filter(|_| !link.broken) else {
                    continue;
                };
                match self.link_name(target, &bodies) {
                    LinkNow::There => {}
                    LinkNow::Gone => broken.push(i),
                    LinkNow::Named(component, name) => {
                        let whole = self.whole_name(component, &name);
                        if link.name != name && link.name != whole {
                            let far = component != page.component || link.name.contains('/');
                            names.insert(i, if far { whole } else { name });
                        }
                    }
                }
            }
            if names.is_empty() && broken.is_empty() {
                continue;
            }
            let mut page = (**page).clone();
            page.text = rename_links(&page.text, |i| names.get(&i).cloned());
            for (i, name) in names {
                page.links[i].name = name;
            }
            for i in broken {
                page.links[i].broken = true;
            }
            changed.push((at, page));
        }
        let any = !changed.is_empty();
        for (at, page) in changed {
            let (id, before) = (page.id, self.notebook.pages[at].clone());
            self.notebook.pages[at] = Arc::new(page);
            self.sections_follow_page(id, &before.text);
        }
        if any {
            self.comments_follow_lines();
        }
    }

    /// The records take their lines' words where a rename changed a link in a
    /// to-do.
    fn comments_follow_lines(&mut self) {
        let lines: BTreeMap<u32, String> = self
            .notebook
            .pages
            .iter()
            .filter(|p| p.has_todos())
            .flat_map(|p| todo_lines(&p.text))
            .filter_map(|l| Some((l.id?, l.text)))
            .collect();
        for comment in &mut self.comments {
            if let Some(text) = lines.get(&comment.id)
                && todo_text(&comment.text) != *text
            {
                comment.text.clone_from(text);
            }
        }
    }

    /// The drawings that show a section of page `id` name it by its heading's
    /// words of now, where an edit of the page (`before` is its text until
    /// now) wrote the heading anew.
    fn sections_follow_page(&mut self, id: u32, before: &str) {
        let shows = |note: &SheetNote| {
            let placed = note.notebook_page.as_ref();
            placed.is_some_and(|p| p.page == id && p.section.is_some())
        };
        if !self
            .drawings
            .iter()
            .flat_map(|d| d.sheets.iter())
            .any(|s| s.notes.iter().any(shows))
        {
            return;
        }
        let Some(page) = self.notebook.pages.iter().find(|p| p.id == id) else {
            return;
        };
        let renamed = renamed_headings(before, &page.text);
        if renamed.is_empty() {
            return;
        }
        for drawing in &mut self.drawings {
            if !drawing.sheets.iter().any(|s| s.notes.iter().any(shows)) {
                continue;
            }
            for sheet in &mut drawing.sheets {
                if !sheet.notes.iter().any(shows) {
                    continue;
                }
                for note in sheet.notes.iter_mut().filter(|n| shows(n)) {
                    let Some(section) =
                        note.notebook_page.as_mut().and_then(|p| p.section.as_mut())
                    else {
                        continue;
                    };
                    if let Some((_, now)) = renamed.iter().find(|(old, _)| old == section) {
                        section.clone_from(now);
                    }
                }
            }
        }
    }

    /// `Bracket/Hole 1`; an item of the root without a component's name.
    pub(crate) fn whole_name(&self, component: ComponentUid, name: &str) -> String {
        match self.assembly.component(component) {
            Some(c) if !component.is_root() => format!("{}/{name}", c.name),
            _ => name.to_owned(),
        }
    }

    /// Everything a link can be about, in the order of the kinds.
    pub(crate) fn link_items(&self, bodies: &BTreeMap<BodyUid, String>) -> Vec<LinkItem> {
        let mut items = Vec::new();
        let mut add =
            |target: LinkTarget, name: &str, component: ComponentUid, kind: &'static str| {
                items.push(LinkItem {
                    target,
                    name: name.to_owned(),
                    component,
                    kind,
                });
            };
        let root = ComponentUid::ROOT;
        let item = |target: CommentTarget| LinkTarget::Item(Box::new(target));
        for component in &self.assembly.components {
            add(
                LinkTarget::Component(component.uid),
                &component.name,
                root,
                "component",
            );
        }
        for (uid, name) in bodies {
            if let Some(entry) = self.entry(uid.feature) {
                let target = CommentTarget {
                    body: Some(*uid),
                    ..CommentTarget::default()
                };
                add(item(target), name, entry.component, "body");
            }
        }
        for feature in &self.features {
            let target = CommentTarget {
                feature: Some(feature.uid),
                ..CommentTarget::default()
            };
            add(item(target), &feature.name, feature.component, "feature");
        }
        for id in self.parameters.iter().map(|p| p.id()) {
            let name = self.parameters.name(id);
            let target = CommentTarget {
                parameter: Some(name.clone()),
                ..CommentTarget::default()
            };
            add(item(target), &name, root, "parameter");
        }
        for annotation in &self.annotations {
            add(
                LinkTarget::Annotation(annotation.number),
                &annotation.name,
                root,
                "annotation",
            );
        }
        for place in &self.notebook.places {
            add(
                LinkTarget::Place(place.id),
                &place.name,
                place.component,
                "place",
            );
        }
        for comment in &self.comments {
            add(
                LinkTarget::Todo(comment.id),
                &todo_name(comment.id),
                root,
                "todo",
            );
        }
        for page in &self.notebook.pages {
            add(
                LinkTarget::Page(page.id),
                &page.name,
                page.component,
                "page",
            );
        }
        for drawing in &self.drawings {
            add(
                LinkTarget::Drawing(drawing.uid),
                &drawing.name,
                drawing.component,
                "drawing",
            );
        }
        for file in &self.notebook.files {
            add(LinkTarget::File(file.id), &file.name, root, "file");
        }
        items
    }
}

/// How a to-do is named in a link.
pub fn todo_name(id: u32) -> String {
    format!("To-do {id}")
}

/// What a link's target is called now ([`DocState::link_name`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkNow {
    /// Its component and its name there.
    Named(ComponentUid, String),
    /// There, without a name of its own to follow.
    There,
    Gone,
}

/// The items of `items` called `name`, looked up from `component`: written
/// in full (`Bracket/Hole 1`), or its own first, then the whole design's.
/// Exact names go before those that differ in upper and lower case.
pub fn find_link(
    items: &[LinkItem],
    whole: impl Fn(&LinkItem) -> String,
    name: &str,
    component: ComponentUid,
) -> Vec<LinkTarget> {
    let folded = name.to_lowercase();
    let exact = |text: &str| text == name;
    let alike = |text: &str| text.to_lowercase() == folded;
    let rounds: [&dyn Fn(&LinkItem) -> bool; 6] = [
        &|i| i.component == component && exact(&i.name),
        &|i| i.component == component && alike(&i.name),
        &|i| exact(&i.name),
        &|i| exact(&whole(i)),
        &|i| alike(&i.name),
        &|i| alike(&whole(i)),
    ];
    for round in rounds {
        let found: Vec<LinkTarget> = items
            .iter()
            .filter(|i| round(i))
            .map(|i| i.target.clone())
            .collect();
        if !found.is_empty() {
            return found;
        }
    }
    Vec::new()
}

impl<K: Kernel> Document<K> {
    /// The Notebook.
    pub fn notebook(&self) -> &Notebook {
        &self.state.notebook
    }

    /// The page of this id (`N3`).
    pub fn page(&self, id: &str) -> Result<&Page, ModelError> {
        Ok(&self.state.notebook.pages[self.page_index(id)?])
    }

    /// Everything a link can be about.
    pub fn link_items(&self) -> Vec<LinkItem> {
        self.state.link_items(&self.shown_body_names())
    }

    /// What a link's target is called now.
    pub fn link_now(&self, target: &LinkTarget) -> LinkNow {
        self.state.link_name(target, &self.shown_body_names())
    }

    pub(super) fn shown_body_names(&self) -> BTreeMap<BodyUid, String> {
        super::display_names(&self.state, &self.result)
    }

    /// The items a name fits, from a page of `component`.
    pub fn find_link(&self, name: &str, component: ComponentUid) -> Vec<LinkTarget> {
        self.find_link_in(&self.link_items(), name, component)
    }

    /// [`Self::find_link`] among `items` ([`Self::link_items`]), for many
    /// names.
    pub fn find_link_in(
        &self,
        items: &[LinkItem],
        name: &str,
        component: ComponentUid,
    ) -> Vec<LinkTarget> {
        find_link(
            items,
            |i| self.state.whole_name(i.component, &i.name),
            name,
            component,
        )
    }

    /// `Bracket/Hole 1`: an item's name from any page.
    pub fn whole_link_name(&self, component: ComponentUid, name: &str) -> String {
        self.state.whole_name(component, name)
    }

    fn page_index(&self, id: &str) -> Result<usize, ModelError> {
        notebook_number(id, "N")
            .and_then(|n| self.state.notebook.pages.iter().position(|p| p.id == n))
            .ok_or_else(|| invalid(format!("there is no page {}", id.trim())))
    }

    /// A component whose Notebook can be changed here.
    fn notebook_component(&self, component: ComponentUid) -> Result<ComponentUid, ModelError> {
        if !component.is_root() && !self.state.assembly.exists(component) {
            return Err(invalid(format!("there is no component {component}")));
        }
        if self.state.assembly.is_linked(component) {
            return Err(invalid(
                "the component is a linked design: open that design to change its Notebook",
            ));
        }
        Ok(component)
    }

    /// Makes a page with this text; an undo step `New Page`. Returns its id.
    /// A name the folder has already gets a number.
    pub fn add_page(
        &mut self,
        name: &str,
        component: ComponentUid,
        folder: &str,
        content: &PageContent<'_>,
        author: PageAuthor<'_>,
    ) -> Result<String, ModelError> {
        let name = name_of(name, "a page")?;
        let folder = folder_of(folder)?;
        let component = self.notebook_component(component)?;
        let text = page_text(content.text)?;
        self.check_links(content.links)?;
        let id = self.state.notebook.next_page;
        let bodies = self.shown_body_names();
        let mut items = self.link_items();
        self.apply_with(|state| {
            state.take_files(content.files, &mut items)?;
            let name = state
                .notebook
                .free_page_name(&name, component, &folder, None);
            let called = name.clone();
            state.notebook.add_folder(component, &folder);
            state.notebook.next_page = id
                .checked_add(1)
                .ok_or_else(|| invalid("no page ids are left"))?;
            state.notebook.pages.push(Arc::new(Page {
                id,
                name,
                component,
                folder,
                todos: false,
                text,
                links: Vec::new(),
                pin: None,
            }));
            let at = state.notebook.pages.len() - 1;
            state.todos_follow_page(at, "", &[], author)?;
            state.tie_page_to(id, &PageBefore::default(), content.links, &items)?;
            state.tie_waiting_links(&called, &bodies);
            Ok(("New Page".to_owned(), (), false))
        })?;
        Ok(format!("N{id}"))
    }

    /// Gives a page another text; an undo step `Edit Page`, none when it
    /// stays. Returns whether it changed.
    pub fn edit_page(
        &mut self,
        id: &str,
        content: &PageContent<'_>,
        author: PageAuthor<'_>,
    ) -> Result<bool, ModelError> {
        let at = self.page_index(id)?;
        let text = page_text(content.text)?;
        self.check_links(content.links)?;
        let page = &self.state.notebook.pages[at];
        self.notebook_component(page.component)?;
        if page.text == text && content.files.is_empty() {
            // The same text may give a link another target.
            let content = PageContent {
                text: &text,
                ..*content
            };
            if content.links.is_empty() || self.tied_links(id, &content)? == page.links {
                return Ok(false);
            }
        }
        let number = page.id;
        let mut items = self.link_items();
        self.apply_with(|state| {
            state.take_files(content.files, &mut items)?;
            let page = Arc::make_mut(&mut state.notebook.pages[at]);
            let before = std::mem::replace(&mut page.text, text);
            let old = std::mem::take(&mut page.links);
            state.todos_follow_page(at, &before, &old, author)?;
            let moved = todo_links(&before, &old);
            let was = PageBefore {
                text: &before,
                links: &old,
                unmarked: content.unmarked,
                moved: (!content.unmarked).then_some(&moved),
            };
            state.tie_page_to(number, &was, content.links, &items)?;
            state.sections_follow_page(number, &before);
            Ok(("Edit Page".to_owned(), (), false))
        })?;
        Ok(true)
    }

    /// The targets an edit gives are there.
    /// [`Document::edit_page`] as more of the same stretch of writing: the
    /// undo step before, when it is this page's edit alone, takes this one
    /// in, so that one Undo takes the whole stretch back.
    pub fn continue_page(
        &mut self,
        id: &str,
        content: &PageContent<'_>,
        author: PageAuthor<'_>,
    ) -> Result<bool, ModelError> {
        let number = self.state.notebook.pages[self.page_index(id)?].id;
        let now = &self.state.notebook.pages;
        let joins = self.undo.last().is_some_and(|step| {
            let was = &step.state.notebook.pages;
            step.label == "Edit Page"
                && was.len() == now.len()
                && was
                    .iter()
                    .zip(now)
                    .all(|(was, now)| was.id == now.id && (was == now || was.id == number))
        });
        let steps = self.undo.len();
        let changed = self.edit_page(id, content, author)?;
        if joins
            && self.undo.len() == steps + 1
            && self
                .undo
                .last()
                .is_some_and(|step| step.files.is_empty() && step.poses.is_empty())
        {
            self.undo.pop();
        }
        Ok(changed)
    }

    fn check_links(&self, links: &[ChosenLink]) -> Result<(), ModelError> {
        let bodies = if links.is_empty() {
            BTreeMap::new()
        } else {
            self.shown_body_names()
        };
        for link in links {
            if let LinkTarget::Item(item) = &link.target {
                item.kind().map_err(invalid)?;
            }
            if self.state.link_name(&link.target, &bodies) == LinkNow::Gone {
                return Err(invalid(format!(
                    "the link {} has no target that is in the design",
                    link.name
                )));
            }
        }
        Ok(())
    }

    /// The links of page `id` as an edit of it with this content would tie
    /// them, for the page's panel while it is written.
    pub fn tied_links(
        &self,
        id: &str,
        content: &PageContent<'_>,
    ) -> Result<Vec<PageLink>, ModelError> {
        let page = self.page(id)?;
        let mut draft = page.clone();
        content.text.clone_into(&mut draft.text);
        let before = PageBefore {
            text: &page.text,
            links: &page.links,
            unmarked: content.unmarked,
            moved: None,
        };
        let items = self.link_items();
        tie_given(&mut draft, &before, content.links, &|name, component| {
            self.find_link_in(&items, name, component)
        })?;
        Ok(draft.links)
    }

    /// Keeps a picture or another file with the pages; an undo step `Attach
    /// File`, none when the same file is there. Returns its number.
    pub fn add_notebook_file(&mut self, file: &NewFile) -> Result<u32, ModelError> {
        if let Some(id) = self.state.same_file(file) {
            return Ok(id);
        }
        self.apply_with(|state| {
            state.take_files(std::slice::from_ref(file), &mut Vec::new())?;
            Ok(("Attach File".to_owned(), (), false))
        })?;
        self.state
            .same_file(file)
            .ok_or_else(|| invalid("the file was not kept"))
    }

    /// A file as the design would keep it beside those `pending`, under a free
    /// name, and whether it is there already; or why it is not kept.
    pub fn file_to_keep(
        &self,
        file: NewFile,
        pending: &[NewFile],
    ) -> Result<(NewFile, bool), ModelError> {
        let name = file_name(&file.name)?;
        check_file(&name, &file.bytes)?;
        let mut file = NewFile {
            name,
            bytes: file.bytes,
        };
        let same = |f: &NewFile| f.name == file.name && f.bytes == file.bytes;
        if self.state.same_file(&file).is_some() || pending.iter().any(same) {
            return Ok((file, true));
        }
        let taken = |name: &str| {
            pending
                .iter()
                .any(|f| f.name.to_lowercase() == name.to_lowercase())
        };
        let wanted = file.name.clone();
        file.name = self.state.notebook.free_file_name(&wanted);
        let (stem, extension) = match wanted.rfind('.').filter(|at| *at > 0) {
            Some(at) => wanted.split_at(at),
            None => (wanted.as_str(), ""),
        };
        let mut n = 2_u32;
        while taken(&file.name) {
            let next = format!("{stem} {n}{extension}");
            file.name = self.state.notebook.free_file_name(&next);
            n += 1;
        }
        Ok((file, false))
    }

    /// The pages of a linked component's own design, read from its file: its
    /// Notebook is changed there, not here.
    pub fn linked_notebook(&self, component: ComponentUid) -> Result<LinkedNotebook, ModelError> {
        let link = self
            .state
            .assembly
            .component(component)
            .and_then(|c| c.link.as_ref())
            .ok_or_else(|| invalid("the component is not a linked design"))?;
        let (_, source) = self.read_link(link, None)?;
        let values = |page: &Page| {
            let value = |link: &PageLink| match &link.target {
                Some(LinkTarget::Item(item)) if !link.broken => source.parameter_value_text(
                    item.parameter.as_deref()?,
                    ValueStyle::shown(DecimalSeparator::default()),
                    None,
                ),
                _ => None,
            };
            page.links.iter().map(value).collect()
        };
        Ok(LinkedNotebook {
            path: link.path.clone(),
            pages: source
                .notebook
                .pages
                .iter()
                .map(|p| LinkedPage {
                    values: values(p),
                    component: (!p.component.is_root())
                        .then(|| {
                            source
                                .assembly
                                .component(p.component)
                                .map(|c| c.name.clone())
                        })
                        .flatten(),
                    page: p.clone(),
                })
                .collect(),
            files: source.notebook.files.clone(),
        })
    }

    /// Adds pages read from a folder with their files; an undo step `Import
    /// Notebook`. Returns the pages' ids.
    pub fn import_pages(
        &mut self,
        pages: &[ImportedPage],
        files: &[NewFile],
    ) -> Result<Vec<String>, ModelError> {
        let mut ready = Vec::new();
        for page in pages {
            let mut page = page.clone();
            page.name = name_of(&page.name, "a page")?;
            page.folder = folder_of(&page.folder)?;
            page.component = self.notebook_component(page.component)?;
            page.text = page_text(&page.text)?;
            ready.push(page);
        }
        let bodies = self.shown_body_names();
        let author = PageAuthor {
            name: Some(IMPORT_AUTHOR),
            may_resolve: true,
        };
        let ids = self.apply_with(|state| {
            state.take_files(files, &mut Vec::new())?;
            let mut ids = Vec::new();
            for page in ready {
                let id = state.notebook.next_page;
                state.notebook.next_page = id
                    .checked_add(1)
                    .ok_or_else(|| invalid("no page ids are left"))?;
                let there = |p: &Arc<Page>| p.todos && p.component == page.component;
                let todos = page.todos_page && !state.notebook.pages.iter().any(there);
                let name =
                    state
                        .notebook
                        .free_page_name(&page.name, page.component, &page.folder, None);
                state.notebook.add_folder(page.component, &page.folder);
                state.notebook.pages.push(Arc::new(Page {
                    id,
                    name,
                    component: page.component,
                    folder: page.folder,
                    todos,
                    text: page.text,
                    links: Vec::new(),
                    pin: None,
                }));
                let at = state.notebook.pages.len() - 1;
                state.todos_follow_page(at, "", &[], author)?;
                state.take_said(id, page.todos)?;
                ids.push(id);
            }
            // Now that every page is there to be linked to.
            let items = state.link_items(&bodies);
            for id in &ids {
                state.tie_page(*id, &PageBefore::default(), &items);
            }
            Ok(("Import Notebook".to_owned(), ids, false))
        })?;
        Ok(ids.iter().map(|id| format!("N{id}")).collect())
    }

    /// Takes a picture or a file out of the design; an undo step `Delete
    /// File`. The links to it are broken.
    pub fn delete_notebook_file(&mut self, name: &str) -> Result<(), ModelError> {
        let at = self
            .state
            .notebook
            .files
            .iter()
            .position(|f| f.name == name.trim())
            .ok_or_else(|| invalid(format!("the Notebook has no file {}", name.trim())))?;
        self.apply_with(|state| {
            state.notebook.files.remove(at);
            Ok(("Delete File".to_owned(), (), false))
        })
    }

    /// Renames a page; an undo step `Rename Page`, none when the name stays.
    pub fn rename_page(&mut self, id: &str, name: &str) -> Result<bool, ModelError> {
        let at = self.page_index(id)?;
        let name = name_of(name, "a page")?;
        let page = &self.state.notebook.pages[at];
        self.notebook_component(page.component)?;
        if page.name == name {
            return Ok(false);
        }
        let free =
            self.state
                .notebook
                .free_page_name(&name, page.component, &page.folder, Some(page.id));
        if free != name {
            return Err(invalid(format!(
                "the folder has a page named {name} already"
            )));
        }
        let bodies = self.shown_body_names();
        self.apply_with(|state| {
            Arc::make_mut(&mut state.notebook.pages[at])
                .name
                .clone_from(&name);
            state.tie_waiting_links(&name, &bodies);
            Ok(("Rename Page".to_owned(), (), false))
        })?;
        Ok(true)
    }

    /// Moves a page to a folder, and before another page of it (at its end
    /// without one); an undo step `Move Page`.
    pub fn move_page(
        &mut self,
        id: &str,
        folder: Option<&str>,
        before: Option<&str>,
    ) -> Result<bool, ModelError> {
        let at = self.page_index(id)?;
        let page = &self.state.notebook.pages[at];
        let component = self.notebook_component(page.component)?;
        let folder = match folder {
            Some(folder) => folder_of(folder)?,
            None => page.folder.clone(),
        };
        let next = before.map(|id| self.page(id).map(|p| p.id)).transpose()?;
        let number = page.id;
        if next == Some(number) {
            return Ok(false);
        }
        let name = self
            .state
            .notebook
            .free_page_name(&page.name, component, &folder, Some(number));
        let old = self.state.notebook.clone();
        let mut moved = old.clone();
        let mut page = moved.pages.remove(at);
        let changed = Arc::make_mut(&mut page);
        changed.folder.clone_from(&folder);
        changed.name = name;
        moved.add_folder(component, &folder);
        let to = next
            .and_then(|n| moved.pages.iter().position(|p| p.id == n))
            .unwrap_or(moved.pages.len());
        moved.pages.insert(to, page);
        if moved == old {
            return Ok(false);
        }
        self.apply_with(|state| {
            state.notebook = moved;
            Ok(("Move Page".to_owned(), (), false))
        })?;
        Ok(true)
    }

    /// Deletes a page; an undo step `Delete Page`. Its to-dos go with it when
    /// the user deletes it, and to the To-dos page when an assistant does.
    pub fn delete_page(&mut self, id: &str, author: PageAuthor<'_>) -> Result<(), ModelError> {
        let at = self.page_index(id)?;
        self.notebook_component(self.state.notebook.pages[at].component)?;
        self.apply_with(|state| {
            state.drop_page(at, author)?;
            Ok(("Delete Page".to_owned(), (), false))
        })
    }

    /// Pins a page, or takes its pin away (no target); an undo step `Pin
    /// Page` or `Remove Pin`. The API has found the target and its place.
    pub fn pin_page(
        &mut self,
        id: &str,
        pin: Option<(LinkTarget, PinShows, Option<Vec3>)>,
    ) -> Result<bool, ModelError> {
        let at = self.page_index(id)?;
        let page = &self.state.notebook.pages[at];
        self.notebook_component(page.component)?;
        let pin = match pin {
            None => None,
            Some((target, shows, place)) => {
                let target = match target {
                    LinkTarget::Item(item) => {
                        let item = item.normalized();
                        item.kind().map_err(invalid)?;
                        LinkTarget::Item(Box::new(item))
                    }
                    LinkTarget::Component(uid) => LinkTarget::Component(uid),
                    _ => return Err(invalid("a page is pinned to something of the model")),
                };
                Some(PagePin {
                    target,
                    shows,
                    place,
                    lost: false,
                })
            }
        };
        if page.pin == pin {
            return Ok(false);
        }
        let label = if pin.is_some() {
            "Pin Page"
        } else {
            "Remove Pin"
        };
        self.apply_with(|state| {
            Arc::make_mut(&mut state.notebook.pages[at]).pin = pin;
            Ok((label.to_owned(), (), false))
        })?;
        Ok(true)
    }

    /// Makes a folder; an undo step `New Folder`, none when it is there.
    pub fn add_page_folder(
        &mut self,
        component: ComponentUid,
        path: &str,
    ) -> Result<bool, ModelError> {
        let component = self.notebook_component(component)?;
        let path = folder_of(path)?;
        if path.is_empty() {
            return Err(invalid("a folder needs a name"));
        }
        let folder = PageFolder { component, path };
        if self.state.notebook.folders.contains(&folder) {
            return Ok(false);
        }
        self.apply_with(|state| {
            state.notebook.add_folder(component, &folder.path);
            Ok(("New Folder".to_owned(), (), false))
        })?;
        Ok(true)
    }

    /// Renames or moves a folder with what is in it; an undo step `Rename
    /// Folder`.
    pub fn rename_page_folder(
        &mut self,
        component: ComponentUid,
        path: &str,
        to: &str,
    ) -> Result<bool, ModelError> {
        let component = self.notebook_component(component)?;
        let (path, to) = (folder_of(path)?, folder_of(to)?);
        self.page_folder(component, &path)?;
        if path == to {
            return Ok(false);
        }
        if to.is_empty() || within(&to, &path) {
            return Err(invalid("a folder cannot be moved into itself"));
        }
        let taken = PageFolder {
            component,
            path: to.clone(),
        };
        if self.state.notebook.folders.contains(&taken) {
            return Err(invalid("there is a folder of this name already"));
        }
        self.apply_with(|state| {
            let moved = |old: &str| format!("{to}{}", &old[path.len()..]);
            for folder in &mut state.notebook.folders {
                if folder.component == component && within(&folder.path, &path) {
                    folder.path = moved(&folder.path);
                }
            }
            for page in &mut state.notebook.pages {
                if page.component == component && within(&page.folder, &path) {
                    let page = Arc::make_mut(page);
                    page.folder = moved(&page.folder);
                }
            }
            state.notebook.add_folder(component, &to);
            Ok(("Rename Folder".to_owned(), (), false))
        })?;
        Ok(true)
    }

    /// Deletes a folder with its pages; an undo step `Delete Folder`.
    pub fn delete_page_folder(
        &mut self,
        component: ComponentUid,
        path: &str,
        author: PageAuthor<'_>,
    ) -> Result<(), ModelError> {
        let component = self.notebook_component(component)?;
        let path = folder_of(path)?;
        self.page_folder(component, &path)?;
        self.apply_with(|state| {
            while let Some(at) = state
                .notebook
                .pages
                .iter()
                .position(|p| p.component == component && within(&p.folder, &path))
            {
                state.drop_page(at, author)?;
            }
            state
                .notebook
                .folders
                .retain(|f| f.component != component || !within(&f.path, &path));
            Ok(("Delete Folder".to_owned(), (), false))
        })
    }

    fn page_folder(&self, component: ComponentUid, path: &str) -> Result<(), ModelError> {
        let there = self
            .state
            .notebook
            .folders
            .iter()
            .any(|f| f.component == component && f.path == path);
        if there {
            Ok(())
        } else {
            Err(invalid(format!("the Notebook has no folder {path}")))
        }
    }

    /// Shows or hides the pins of a component's Notebook: an undo step, as
    /// the Browser's other eyes are.
    pub fn show_notebook_pins(
        &mut self,
        component: ComponentUid,
        shown: bool,
    ) -> Result<bool, ModelError> {
        if !component.is_root() && !self.state.assembly.exists(component) {
            return Err(invalid(format!("there is no component {component}")));
        }
        if self.state.notebook.hidden_pins.contains(&component) != shown {
            return Ok(false);
        }
        let label = if shown { "Show Pins" } else { "Hide Pins" };
        self.apply_with(|state| {
            state.notebook.hidden_pins.retain(|c| *c != component);
            if !shown {
                state.notebook.hidden_pins.push(component);
            }
            Ok((label.to_owned(), (), false))
        })?;
        Ok(true)
    }

    /// Names a face, an edge, a vertex or a point; an undo step `New Named
    /// Place`. Returns its id. The API has found the target and its place.
    pub fn add_named_place(
        &mut self,
        name: &str,
        target: CommentTarget,
        place: Option<Vec3>,
    ) -> Result<String, ModelError> {
        let name = name_of(name, "a Named Place")?;
        let target = named_place_target(target)?;
        let component = self.notebook_component(self.place_home(&target))?;
        self.free_place_name(&name, component, None)?;
        let id = self.state.notebook.next_place;
        let next = id
            .checked_add(1)
            .ok_or_else(|| invalid("no Named Place ids are left"))?;
        self.apply_with(|state| {
            state.notebook.next_place = next;
            state.notebook.places.push(NamedPlace {
                id,
                name,
                component,
                target,
                hidden: false,
                place,
                lost: false,
            });
            Ok(("New Named Place".to_owned(), (), false))
        })?;
        Ok(format!("P{id}"))
    }

    /// The component a place on `target` belongs to, a linked one's too.
    fn place_home(&self, target: &CommentTarget) -> ComponentUid {
        let feature = target.body.map(|b| b.feature).or(target.sketch);
        feature
            .and_then(|uid| self.state.entry(uid).map(|f| f.component))
            .or(target.component)
            .unwrap_or(ComponentUid::ROOT)
    }

    fn free_place_name(
        &self,
        name: &str,
        component: ComponentUid,
        but: Option<u32>,
    ) -> Result<(), ModelError> {
        let taken = self.state.notebook.places.iter().any(|p| {
            p.component == component
                && Some(p.id) != but
                && p.name.to_lowercase() == name.to_lowercase()
        });
        if taken {
            return Err(invalid(format!(
                "the component has a Named Place {name} already"
            )));
        }
        Ok(())
    }

    fn place_index(&self, id: &str) -> Result<usize, ModelError> {
        notebook_number(id, "P")
            .and_then(|n| self.state.notebook.places.iter().position(|p| p.id == n))
            .ok_or_else(|| invalid(format!("there is no Named Place {}", id.trim())))
    }

    /// Changes a Named Place's name, what it names or its eye; one undo step,
    /// none when nothing changes.
    pub fn edit_named_place(
        &mut self,
        id: &str,
        name: Option<&str>,
        target: Option<(CommentTarget, Option<Vec3>)>,
        visible: Option<bool>,
    ) -> Result<bool, ModelError> {
        let at = self.place_index(id)?;
        let mut place = self.state.notebook.places[at].clone();
        self.notebook_component(place.component)?;
        let mut label = "Edit Named Place";
        if let Some(visible) = visible {
            place.hidden = !visible;
            label = if visible {
                "Show Named Place"
            } else {
                "Hide Named Place"
            };
        }
        if let Some((target, found)) = target {
            place.target = named_place_target(target)?;
            place.component = self.notebook_component(self.place_home(&place.target))?;
            place.place = found;
            place.lost = false;
            label = "Move Named Place";
        }
        if let Some(name) = name {
            place.name = name_of(name, "a Named Place")?;
            label = "Rename Named Place";
        }
        self.free_place_name(&place.name, place.component, Some(place.id))?;
        if self.state.notebook.places[at] == place {
            return Ok(false);
        }
        self.apply_with(|state| {
            state.notebook.places[at] = place;
            Ok((label.to_owned(), (), false))
        })?;
        Ok(true)
    }

    /// Deletes a Named Place; an undo step.
    pub fn delete_named_place(&mut self, id: &str) -> Result<(), ModelError> {
        let at = self.place_index(id)?;
        self.notebook_component(self.state.notebook.places[at].component)?;
        self.apply_with(|state| {
            state.notebook.places.remove(at);
            Ok(("Delete Named Place".to_owned(), (), false))
        })
    }

    /// Pins a to-do to a whole component; its record's target is the design.
    pub fn todo_on_component(
        &mut self,
        todo: u32,
        component: ComponentUid,
    ) -> Result<(), ModelError> {
        if !self.state.assembly.exists(component) {
            return Err(invalid(format!("there is no component {component}")));
        }
        self.comment(&format!("C{todo}"))?;
        self.apply_with(|state| {
            let list = &mut state.notebook.component_todos;
            list.retain(|t| t.todo != todo);
            list.push(ComponentTodo { todo, component });
            if let Some(comment) = state.comments.iter_mut().find(|c| c.id == todo) {
                comment.target = CommentTarget {
                    design: true,
                    ..CommentTarget::default()
                };
                comment.place = None;
                comment.orphaned = false;
            }
            Ok((format!("Retarget C{todo}"), (), false))
        })
    }

    /// Takes where the pages' pins and the Named Places are at the marker
    /// after a change, as the API found them (none: gone, which keeps the
    /// last place). No undo step, as [`Self::settle_comments`].
    pub fn settle_notebook_places(
        &mut self,
        pins: &[(u32, Option<Option<Vec3>>)],
        places: &[(u32, Option<Option<Vec3>>)],
    ) {
        let settle = |place: &mut Option<Vec3>, lost: &mut bool, found: Option<Option<Vec3>>| {
            *lost = found.is_none();
            if let Some(Some(at)) = found {
                *place = Some(at);
            }
        };
        for (id, found) in pins {
            let page = self.state.notebook.pages.iter_mut().find(|p| p.id == *id);
            if let Some(page) = page
                && let Some(mut pin) = page.pin.clone()
            {
                settle(&mut pin.place, &mut pin.lost, *found);
                if page.pin.as_ref() != Some(&pin) {
                    Arc::make_mut(page).pin = Some(pin);
                }
            }
        }
        for (id, found) in places {
            if let Some(p) = self.state.notebook.places.iter_mut().find(|p| p.id == *id) {
                settle(&mut p.place, &mut p.lost, *found);
            }
        }
    }
}

impl DocState {
    /// The replies, the resolutions and the pictures of page `id`'s to-dos, in
    /// the order of its checkboxes.
    fn take_said(&mut self, id: u32, todos: Vec<ImportedTodo>) -> Result<(), ModelError> {
        let lines = match self.notebook.page(id) {
            Some(page) if page.has_todos() => todo_lines(&page.text),
            _ => return Ok(()),
        };
        for (line, said) in lines.iter().zip(todos) {
            let found = self.comments.iter_mut().find(|c| Some(c.id) == line.id);
            let Some(comment) = found else {
                continue;
            };
            let words = |(author, text): (String, String)| {
                let (author, text) = (author.trim().to_owned(), text.trim().to_owned());
                (!author.is_empty() && !text.is_empty()).then_some((author, text))
            };
            for (author, text) in said.replies.into_iter().filter_map(words) {
                comment.replies.push(CommentReply {
                    author,
                    text,
                    created: now(),
                    attachments: Vec::new(),
                });
            }
            if let Some((author, text)) = said.resolution.and_then(words) {
                comment.resolution = Some(text);
                comment.addressed_by = Some(author);
            }
            for image in said.images {
                let source = AttachmentSource {
                    bytes: image.bytes,
                    name: image.name,
                };
                let next = self.next_attachment;
                comment
                    .attachments
                    .push(source.attach(next).map_err(invalid)?);
                self.next_attachment = next
                    .checked_add(1)
                    .ok_or_else(|| invalid("no image ids are left"))?;
            }
        }
        Ok(())
    }

    /// The number of the file that is `file`, name and bytes.
    fn same_file(&self, file: &NewFile) -> Option<u32> {
        let named = self
            .notebook
            .files
            .iter()
            .find(|f| f.name == file.name.trim())?;
        (named.data == ImageData::from_bytes(&file.bytes)).then_some(named.id)
    }

    /// Keeps files with the pages, and adds them to what links can be about.
    /// A name that another file has is refused: the text names the file.
    fn take_files(
        &mut self,
        files: &[NewFile],
        items: &mut Vec<LinkItem>,
    ) -> Result<(), ModelError> {
        for file in files {
            let name = file_name(&file.name)?;
            check_file(&name, &file.bytes)?;
            if self.same_file(file).is_some() {
                continue;
            }
            if self.notebook.free_file_name(&name) != name {
                return Err(invalid(format!(
                    "the Notebook has another file named {name} already"
                )));
            }
            let id = self.notebook.next_file;
            self.notebook.next_file = id
                .checked_add(1)
                .ok_or_else(|| invalid("no file ids are left"))?;
            items.push(LinkItem {
                target: LinkTarget::File(id),
                name: name.clone(),
                component: ComponentUid::ROOT,
                kind: "file",
            });
            self.notebook.files.push(Arc::new(NotebookFile {
                id,
                name,
                data: ImageData::from_bytes(&file.bytes),
            }));
        }
        Ok(())
    }

    /// Page `id`'s links after a change of its text.
    fn tie_page(&mut self, id: u32, before: &PageBefore<'_>, items: &[LinkItem]) {
        // (It can only fail for a target that is given.)
        let _ = self.tie_page_to(id, before, &[], items);
    }

    /// Page `id`'s links after an edit of its text that gives targets.
    fn tie_page_to(
        &mut self,
        id: u32,
        before: &PageBefore<'_>,
        given: &[ChosenLink],
        items: &[LinkItem],
    ) -> Result<(), ModelError> {
        let Some(at) = self.notebook.pages.iter().position(|p| p.id == id) else {
            return Ok(());
        };
        let mut page = (*self.notebook.pages[at]).clone();
        tie_given(&mut page, before, given, &|name, component| {
            find_link(
                items,
                |i| self.whole_name(i.component, &i.name),
                name,
                component,
            )
        })?;
        self.notebook.pages[at] = Arc::new(page);
        Ok(())
    }

    /// The Notebooks of components that are gone go with them: their pages
    /// with the to-dos written on them, as when the user deletes the page,
    /// their folders and their Named Places. The to-dos about their geometry
    /// stay, as comments always have: on the root's To-dos page. Run on every
    /// edit, in its undo step.
    pub(crate) fn drop_notebooks_of_gone(&mut self) -> Result<(), ModelError> {
        let notebook = &self.notebook;
        let gone: BTreeSet<ComponentUid> = notebook
            .pages
            .iter()
            .map(|p| p.component)
            .chain(notebook.places.iter().map(|p| p.component))
            .chain(notebook.folders.iter().map(|f| f.component))
            .chain(notebook.hidden_pins.iter().copied())
            .filter(|c| !self.assembly.exists(*c))
            .collect();
        if gone.is_empty() {
            return Ok(());
        }
        let user = PageAuthor {
            name: None,
            may_resolve: true,
        };
        let written = |p: &Arc<Page>| !p.todos && gone.contains(&p.component);
        while let Some(at) = self.notebook.pages.iter().position(written) {
            self.drop_page(at, user)?;
        }
        // The to-dos that stay keep what their links are about.
        let mut moved = BTreeMap::new();
        let left = self.notebook.pages.iter();
        for page in left.filter(|p| gone.contains(&p.component)) {
            moved.extend(todo_links(&page.text, &page.links));
        }
        let notebook = &mut self.notebook;
        notebook.pages.retain(|p| !gone.contains(&p.component));
        notebook.places.retain(|p| !gone.contains(&p.component));
        notebook.folders.retain(|f| !gone.contains(&f.component));
        notebook.hidden_pins.retain(|c| !gone.contains(c));
        self.lines_follow_comments(|_, _| ComponentUid::ROOT, None, &moved);
        Ok(())
    }

    /// Links written before the page they name was there (`name`, new or
    /// renamed) are about it now, where nothing else has the name: as the
    /// next edit of their own page would tie them.
    fn tie_waiting_links(&mut self, name: &str, bodies: &BTreeMap<BodyUid, String>) {
        let waits = |l: &PageLink| {
            l.target.is_none() && !l.broken && l.name.rsplit('/').next() == Some(name)
        };
        let waiting: Vec<Arc<Page>> = self
            .notebook
            .pages
            .iter()
            .filter(|p| p.links.iter().any(waits))
            .cloned()
            .collect();
        if waiting.is_empty() {
            return;
        }
        let items = self.link_items(bodies);
        for page in waiting {
            let before = PageBefore {
                text: &page.text,
                links: &page.links,
                ..PageBefore::default()
            };
            self.tie_page(page.id, &before, &items);
        }
    }

    /// Takes page `at` out, with its to-dos as `author` deletes them.
    fn drop_page(&mut self, at: usize, author: PageAuthor<'_>) -> Result<(), ModelError> {
        let page = Arc::make_mut(&mut self.notebook.pages[at]);
        let id = page.id;
        let before = std::mem::take(&mut page.text);
        let links = std::mem::take(&mut page.links);
        // An assistant's go to a To-dos page, which may be a new one.
        page.todos = false;
        self.todos_follow_page(at, &before, &links, author)?;
        self.notebook.pages.retain(|p| p.id != id);
        Ok(())
    }

    /// Annotations without a number, or with one that another has, take the
    /// next ones. A number is not given again.
    pub(crate) fn number_annotations(&mut self) {
        let mut taken = BTreeSet::new();
        let next = &mut self.notebook.next_annotation;
        for number in self.annotations.iter().map(|a| a.number) {
            *next = (*next).max(number.saturating_add(1));
        }
        for annotation in &mut self.annotations {
            if annotation.number == 0 || !taken.insert(annotation.number) {
                annotation.number = *next;
                taken.insert(*next);
                *next = next.saturating_add(1);
            }
        }
    }

    /// The Notebook as a design file keeps it, with its annotations' marks;
    /// none when it says no more than the comments and the annotations do: a
    /// line for each comment on the root's To-dos page, and the annotations
    /// numbered in their order. So a design from before the Notebook is
    /// written as it was.
    pub(crate) fn notebook_out(&self) -> Option<Notebook> {
        let marked = |state: &Self| {
            let mut notebook = state.notebook.clone();
            notebook.cut.clear();
            notebook.annotations = state
                .annotations
                .iter()
                .map(|a| AnnotationMark {
                    name: a.name.clone(),
                    number: a.number,
                    shows: a.shows,
                })
                .collect();
            notebook
        };
        let mut plain = Self {
            comments: self.comments.clone(),
            annotations: self.annotations.clone(),
            ..Self::default()
        };
        for annotation in &mut plain.annotations {
            annotation.number = 0;
            annotation.shows = AnnotationShows::Full;
        }
        plain.number_annotations();
        plain.lines_follow_comments(|_, _| ComponentUid::ROOT, None, &BTreeMap::new());
        let kept = marked(self);
        (kept != marked(&plain)).then_some(kept)
    }

    /// A Notebook read from a design file, tied to its comments: what the
    /// lines and the records say apart (another version changed a comment) is
    /// the record's, and every link has its entry.
    pub(crate) fn take_notebook(&mut self, mut notebook: Notebook) {
        for mark in std::mem::take(&mut notebook.annotations) {
            if let Some(a) = self.annotations.iter_mut().find(|a| a.name == mark.name) {
                (a.number, a.shows) = (mark.number, mark.shows);
            }
        }
        // One past the largest given, whatever the file says.
        let past = |next: u32, ids: &mut dyn Iterator<Item = u32>| {
            ids.map(|id| id.saturating_add(1))
                .fold(next.max(1), u32::max)
        };
        notebook.next_page = past(notebook.next_page, &mut notebook.pages.iter().map(|p| p.id));
        notebook.next_place = past(
            notebook.next_place,
            &mut notebook.places.iter().map(|p| p.id),
        );
        notebook.next_file = past(notebook.next_file, &mut notebook.files.iter().map(|f| f.id));
        self.notebook = notebook;
        self.number_annotations();
        for page in &mut self.notebook.pages {
            let texts = link_texts(&page.text);
            let whole = texts.len() == page.links.len()
                && texts
                    .iter()
                    .zip(&page.links)
                    .all(|(t, l)| t.name(&page.text) == l.name);
            if !whole {
                // Another program changed the text: a name says which link it
                // is where all links of the name are about the same.
                let entry = |name: &str| {
                    let mut same = page.links.iter().filter(|l| l.name == name);
                    let first = same.next().filter(|first| same.all(|l| l == *first));
                    first.cloned().unwrap_or_else(|| PageLink {
                        name: name.to_owned(),
                        target: None,
                        broken: false,
                    })
                };
                let links = texts.iter().map(|t| entry(t.name(&page.text))).collect();
                Arc::make_mut(page).links = links;
            }
        }
        self.lines_follow_comments(|_, _| ComponentUid::ROOT, None, &BTreeMap::new());
        // A checkbox without a record, as another program may write one, is a
        // to-do too.
        for at in 0..self.notebook.pages.len() {
            let page = &self.notebook.pages[at];
            if page.has_todos()
                && todo_lines(&page.text)
                    .iter()
                    .any(|l| l.id.is_none() && !l.text.is_empty())
            {
                let (text, links) = (page.text.clone(), page.links.clone());
                let user = PageAuthor {
                    name: None,
                    may_resolve: true,
                };
                // (It can only fail when no numbers are left.)
                let _ = self.todos_follow_page(at, &text, &links, user);
            }
        }
    }

    /// The component whose To-dos page takes a new comment.
    pub(crate) fn comment_home(&self, comment: &Comment) -> ComponentUid {
        let on = self
            .notebook
            .component_todos
            .iter()
            .find(|t| t.todo == comment.id)
            .map(|t| t.component);
        match on {
            Some(component)
                if self.assembly.is_linked(component) || !self.assembly.exists(component) =>
            {
                ComponentUid::ROOT
            }
            Some(component) => component,
            None => self.todo_home(&comment.target),
        }
    }
}

/// A file's name as it is kept: no folder, nothing a system or a link cannot
/// hold.
fn file_name(name: &str) -> Result<String, ModelError> {
    let name = name_of(name, "a file")?;
    if name.chars().any(|c| "/\\:*?\"<>".contains(c))
        || name.starts_with('.')
        || name.ends_with('.')
    {
        return Err(invalid(format!("{name} is no name for a file")));
    }
    Ok(name)
}

/// Whether the design keeps this file, or why not.
fn check_file(name: &str, bytes: &[u8]) -> Result<(), ModelError> {
    let limit = if is_picture(name) {
        if image_format(bytes).is_none() {
            return Err(invalid(format!("{name} is no PNG or JPEG picture")));
        }
        MAX_NOTEBOOK_PICTURE
    } else {
        MAX_NOTEBOOK_FILE
    };
    if bytes.len() > limit {
        return Err(invalid(format!("{name} is larger than {} MB", limit >> 20)));
    }
    Ok(())
}

/// A page's text as it is kept, or why it is none.
fn page_text(text: &str) -> Result<String, ModelError> {
    if text.len() > MAX_PAGE_TEXT {
        return Err(invalid(format!(
            "the page is longer than {} MB",
            MAX_PAGE_TEXT >> 20
        )));
    }
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    if text
        .chars()
        .any(|c| c.is_control() && c != '\n' && c != '\t')
    {
        return Err(invalid("the page contains control characters"));
    }
    Ok(text)
}

/// A target a Named Place may have: a face, an edge, a vertex, a sketch's
/// point or a free point.
fn named_place_target(target: CommentTarget) -> Result<CommentTarget, ModelError> {
    let target = target.normalized();
    target.kind().map_err(invalid)?;
    let named = target.at.is_some()
        || target.point.is_some()
        || target.face.is_some()
        || target.edge.is_some()
        || target.vertex.is_some();
    if named {
        Ok(target)
    } else {
        Err(invalid(
            "a Named Place is a face, an edge, a vertex or a point",
        ))
    }
}
