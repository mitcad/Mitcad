// SPDX-License-Identifier: MIT
//! The Notebook (mitcad#8137, `mitcad_model::notebook`,
//! `document/notebook.rs`): the commands on pages, folders, pins, Named
//! Places and files, and the queries `notebook`, `notebook_page`, `link_items`,
//! `notebook_search`, `notebook_file` and `notebook_pieces`. See `reference/notebook.md`.
//!
//! An assistant never reads a page through these answers unread by the user:
//! MCP (`mitcad_mcp::agent_content`) gives it only the pieces the user
//! approved on this computer.

use std::collections::BTreeSet;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::comments::{Found, component_now, target_now, todo_component};
use super::dispatch::named_enum;
use mitcad_model::datum::Vec3;
use mitcad_model::drawing::notebook_page_def::PlacedPage;
use mitcad_model::ids::ComponentUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::notebook::{
    self, LinkTarget, NamedPlace, NoSection, Page, PageLink, PinShows, TodoLine, link_texts,
};
use mitcad_model::{
    AttachmentSource, ChosenLink, CommentStatus, CommentTarget, Document, LinkItem, LinkNow,
    NewFile, PageAuthor, PageContent,
};
use mitcad_model_drawing::DecimalSeparator;
use mitcad_model_drawing::notebook_page::PageContent as DrawnContent;

/// How many items `link_items` and lines `notebook_search` give when no
/// `limit` is given.
const LISTED: usize = 200;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum NotebookCommand {
        "add_page" => AddPage(Box<NewPage>),
        "edit_page" => EditPage(Box<PageEdit>),
        "rename_page" => RenamePage {
            id: String,
            name: String,
        },
        "move_page" => MovePage {
            id: String,
            /// The folder's path, `""` the top; it stays when left out.
            #[serde(default)]
            folder: Option<String>,
            /// The page it goes before; the last when left out.
            #[serde(default)]
            before: Option<String>,
        },
        "delete_page" => DeletePage {
            id: String,
            #[serde(default)]
            author: Option<String>,
        },
        "pin_page" => PinPage {
            id: String,
            /// `null` takes the pin away; left out, it is refused as missing.
            #[serde(deserialize_with = "Option::deserialize")]
            target: Option<Box<LinkTarget>>,
            #[serde(default)]
            shows: PinShows,
        },
        "add_page_folder" => AddFolder {
            path: String,
            #[serde(default)]
            component: Option<ComponentUid>,
        },
        "rename_page_folder" => RenameFolder {
            path: String,
            to: String,
            #[serde(default)]
            component: Option<ComponentUid>,
        },
        "delete_page_folder" => DeleteFolder {
            path: String,
            #[serde(default)]
            component: Option<ComponentUid>,
            #[serde(default)]
            author: Option<String>,
        },
        "set_notebook_pins_visible" => ShowPins {
            visible: bool,
            #[serde(default)]
            component: Option<ComponentUid>,
        },
        "add_named_place" => AddPlace {
            name: String,
            target: Box<CommentTarget>,
        },
        "edit_named_place" => EditPlace {
            id: String,
            #[serde(default)]
            name: Option<String>,
            #[serde(default)]
            target: Option<Box<CommentTarget>>,
            #[serde(default)]
            visible: Option<bool>,
        },
        "delete_named_place" => DeletePlace {
            id: String,
        },
        // A to-do about a whole component: a new one, or one there is.
        "add_component_todo" => AddTodo {
            component: ComponentUid,
            text: String,
            #[serde(default)]
            author: Option<String>,
            #[serde(default)]
            attachments: Vec<FileIn>,
        },
        "pin_todo_to_component" => PinTodo {
            id: String,
            component: ComponentUid,
        },
        "add_notebook_file" => AddFile(FileIn),
        "delete_notebook_file" => DeleteFile {
            name: String,
        },
    }
}

/// `add_page`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct NewPage {
    name: String,
    /// The root when left out.
    #[serde(default)]
    component: Option<ComponentUid>,
    #[serde(default)]
    folder: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    links: Vec<LinkIn>,
    #[serde(default)]
    files: Vec<FileIn>,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    may_resolve: bool,
}

/// `edit_page`: the page's whole text, or `find` and `replace` in it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PageEdit {
    id: String,
    #[serde(default)]
    text: Option<String>,
    /// Words that are on the page once, and what takes their place.
    #[serde(default)]
    find: Option<String>,
    #[serde(default)]
    replace: Option<String>,
    /// Lines written at the page's end.
    #[serde(default)]
    append: Option<String>,
    #[serde(default)]
    links: Vec<LinkIn>,
    #[serde(default)]
    files: Vec<FileIn>,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    may_resolve: bool,
    /// `text` is as the user sees it, without the to-dos' markers: each
    /// to-do keeps the record it had.
    #[serde(default)]
    unmarked: bool,
    /// More of the stretch of writing the last undo step is.
    #[serde(default)]
    continues: bool,
}

/// What a link of the text is about, where its name does not say it alone.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LinkIn {
    name: String,
    target: LinkTarget,
    /// Which of the links of the name: its line in the page's new text, from
    /// 0, and there a place in the name, in UTF-16 units.
    #[serde(default)]
    line: Option<usize>,
    #[serde(default)]
    column: Option<usize>,
}

/// A file a command brings: its bytes in base64 and its name.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FileIn {
    name: String,
    data: String,
}

fn bytes_of(file: &FileIn) -> Result<Vec<u8>, ApiError> {
    mitcad_model::internal::base64::decode(file.data.trim())
        .map_err(|e| ApiError(format!("{}: its data is no base64: {e}", file.name)))
}

fn files_of(files: &[FileIn]) -> Result<Vec<NewFile>, ApiError> {
    files
        .iter()
        .map(|file| {
            Ok(NewFile {
                name: file.name.clone(),
                bytes: bytes_of(file)?,
            })
        })
        .collect()
}

fn links_of(links: &[LinkIn]) -> Vec<ChosenLink> {
    links
        .iter()
        .map(|link| ChosenLink {
            name: link.name.trim().to_owned(),
            target: link.target.clone(),
            line: link.line,
            column: link.column,
        })
        .collect()
}

fn root(component: Option<ComponentUid>) -> ComponentUid {
    component.unwrap_or(ComponentUid::ROOT)
}

/// The page's text after the edit, or why the edit is none.
fn edited(page: &Page, edit: &PageEdit) -> Result<String, ApiError> {
    let given = [
        edit.text.is_some(),
        edit.find.is_some(),
        edit.append.is_some(),
    ];
    if given.iter().filter(|g| **g).count() != 1 || edit.find.is_some() != edit.replace.is_some() {
        return Err(ApiError(
            "edit_page takes the page's text, find with replace, or append".to_owned(),
        ));
    }
    if let Some(text) = &edit.text {
        return Ok(if edit.unmarked {
            notebook::tie_markers(&page.text, text)
        } else {
            text.clone()
        });
    }
    if let Some(more) = &edit.append {
        let gap = if page.text.is_empty() || page.text.ends_with('\n') {
            ""
        } else {
            "\n"
        };
        return Ok(format!("{}{gap}{more}", page.text));
    }
    let find = edit.find.as_deref().unwrap_or_default();
    let count = if find.is_empty() {
        0
    } else {
        page.text.matches(find).count()
    };
    if count != 1 {
        return Err(ApiError(format!(
            "find must be on the page once; it is there {count} times"
        )));
    }
    Ok(page
        .text
        .replacen(find, edit.replace.as_deref().unwrap_or_default(), 1))
}

pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: NotebookCommand,
) -> Result<Value, ApiError> {
    Ok(match command {
        NotebookCommand::AddPage(new) => {
            let (links, files) = (links_of(&new.links), files_of(&new.files)?);
            let id = doc.add_page(
                &new.name,
                root(new.component),
                &new.folder,
                &PageContent {
                    text: &new.text,
                    links: &links,
                    files: &files,
                    unmarked: false,
                },
                PageAuthor {
                    name: new.author.as_deref(),
                    may_resolve: new.may_resolve,
                },
            )?;
            let name = doc.page(&id)?.name.clone();
            json!({"id": id, "name": name})
        }
        NotebookCommand::EditPage(edit) => {
            let text = edited(doc.page(&edit.id)?, &edit)?;
            let files = files_of(&edit.files)?;
            let links = links_of(&edit.links);
            let content = PageContent {
                text: &text,
                links: &links,
                files: &files,
                unmarked: edit.unmarked && edit.text.is_some(),
            };
            let author = PageAuthor {
                name: edit.author.as_deref(),
                may_resolve: edit.may_resolve,
            };
            let changed = if edit.continues {
                doc.continue_page(&edit.id, &content, author)?
            } else {
                doc.edit_page(&edit.id, &content, author)?
            };
            json!({"changed": changed})
        }
        NotebookCommand::RenamePage { id, name } => {
            json!({"changed": doc.rename_page(&id, &name)?})
        }
        NotebookCommand::MovePage { id, folder, before } => {
            json!({"changed": doc.move_page(&id, folder.as_deref(), before.as_deref())?})
        }
        NotebookCommand::DeletePage { id, author } => {
            let author = PageAuthor {
                name: author.as_deref(),
                may_resolve: false,
            };
            doc.delete_page(&id, author)?;
            json!({})
        }
        NotebookCommand::PinPage { id, target, shows } => {
            doc.page(&id)?;
            let pin = match target {
                Some(target) => {
                    let found = pin_now(doc, &target)
                        .map_err(|e| ApiError(format!("the pin's target: {e}")))?;
                    Some((*target, shows, found.place))
                }
                None => None,
            };
            json!({"changed": doc.pin_page(&id, pin)?})
        }
        NotebookCommand::AddFolder { path, component } => {
            json!({"changed": doc.add_page_folder(root(component), &path)?})
        }
        NotebookCommand::RenameFolder {
            path,
            to,
            component,
        } => {
            json!({"changed": doc.rename_page_folder(root(component), &path, &to)?})
        }
        NotebookCommand::DeleteFolder {
            path,
            component,
            author,
        } => {
            let author = PageAuthor {
                name: author.as_deref(),
                may_resolve: false,
            };
            doc.delete_page_folder(root(component), &path, author)?;
            json!({})
        }
        NotebookCommand::ShowPins { visible, component } => {
            json!({"changed": doc.show_notebook_pins(root(component), visible)?})
        }
        NotebookCommand::AddPlace { name, target } => {
            let found =
                target_now(doc, &target).map_err(|e| ApiError(format!("the Named Place: {e}")))?;
            json!({"id": doc.add_named_place(&name, *target, found.place)?})
        }
        NotebookCommand::EditPlace {
            id,
            name,
            target,
            visible,
        } => {
            let target = match target {
                Some(target) => {
                    let found = target_now(doc, &target)
                        .map_err(|e| ApiError(format!("the Named Place: {e}")))?;
                    Some((*target, found.place))
                }
                None => None,
            };
            json!({"changed": doc.edit_named_place(&id, name.as_deref(), target, visible)?})
        }
        NotebookCommand::DeletePlace { id } => {
            doc.delete_named_place(&id)?;
            json!({})
        }
        NotebookCommand::AddTodo {
            component,
            text,
            author,
            attachments,
        } => {
            let images = attachments
                .iter()
                .map(|file| {
                    Ok(AttachmentSource {
                        bytes: bytes_of(file)?,
                        name: file.name.clone(),
                    })
                })
                .collect::<Result<Vec<_>, ApiError>>()?;
            let id = doc.add_component_todo(&text, component, author.as_deref(), &images)?;
            json!({"id": id})
        }
        NotebookCommand::PinTodo { id, component } => {
            let todo = doc.comment(&id)?.id;
            doc.todo_on_component(todo, component)?;
            json!({})
        }
        NotebookCommand::AddFile(file) => {
            let file = NewFile {
                bytes: bytes_of(&file)?,
                name: file.name,
            };
            doc.add_notebook_file(&file)?;
            json!({"name": file.name.trim()})
        }
        NotebookCommand::DeleteFile { name } => {
            doc.delete_notebook_file(&name)?;
            json!({})
        }
    })
}

/// Where a page's pin goes at the marker, or why its target is gone.
fn pin_now<K: Kernel>(doc: &Document<K>, target: &LinkTarget) -> Result<Found, String> {
    match target {
        LinkTarget::Item(item) => target_now(doc, item),
        LinkTarget::Component(component) => component_now(doc, *component),
        _ => Err("a page is pinned to something of the model".to_owned()),
    }
}

/// Finds the pages' pins and the Named Places at the marker after a command
/// and keeps what was found, as `settle_comments_now` does for the to-dos.
pub(super) fn settle_now<K: Kernel>(doc: &mut Document<K>) {
    let notebook = doc.notebook();
    let place = |found: Result<Found, String>| found.ok().map(|f| f.place);
    let pins: Vec<(u32, Option<Option<Vec3>>)> = notebook
        .pages
        .iter()
        .filter_map(|p| Some((p.id, place(pin_now(doc, &p.pin.as_ref()?.target)))))
        .collect();
    let places: Vec<(u32, Option<Option<Vec3>>)> = notebook
        .places
        .iter()
        .map(|p| (p.id, place(target_now(doc, &p.target))))
        .collect();
    if !pins.is_empty() || !places.is_empty() {
        doc.settle_notebook_places(&pins, &places);
    }
}

/// The `notebook` query: `{"pages", "folders", "places", "files",
/// "todos", "component_todos", "hidden_pins"}`; of one component with
/// `component`. A page is listed without its text; `todos` says on which page
/// and line each to-do is.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct NotebookQuery {
    #[serde(default)]
    component: Option<ComponentUid>,
}

pub(crate) fn query<K: Kernel>(doc: &Document<K>, query: &NotebookQuery) -> Value {
    let notebook = doc.notebook();
    let wanted = |component: ComponentUid| query.component.is_none_or(|c| c == component);
    let pages: Vec<Value> = notebook
        .pages
        .iter()
        .filter(|p| wanted(p.component))
        .map(|p| page_json(doc, p))
        .collect();
    let places: Vec<Value> = notebook
        .places
        .iter()
        .filter(|p| wanted(p.component))
        .map(|p| place_json(doc, p))
        .collect();
    let folders: Vec<Value> = notebook
        .folders
        .iter()
        .filter(|f| wanted(f.component))
        .map(|f| json!({"component": f.component, "path": f.path}))
        .collect();
    let files: Vec<Value> = notebook
        .files
        .iter()
        .map(|f| {
            json!({
                "id": format!("F{}", f.id),
                "name": f.name,
                "bytes": decoded_size(f.data.base64()),
                "picture": notebook::is_picture(&f.name),
                "program": notebook::is_program(&f.name),
            })
        })
        .collect();
    let lines: Vec<Value> = notebook
        .pages
        .iter()
        .filter(|p| wanted(p.component) && p.has_todos())
        .flat_map(|p| {
            notebook::todo_lines(&p.text)
                .into_iter()
                .filter_map(move |t| {
                    Some(json!({
                        "id": format!("C{}", t.id?),
                        "page": p.name_id(),
                        "line": t.line,
                    }))
                })
        })
        .collect();
    let todos: Vec<Value> = notebook
        .component_todos
        .iter()
        .filter(|t| wanted(t.component))
        .map(|t| {
            let places = component_now(doc, t.component).map(|f| f.places);
            json!({
                "id": format!("C{}", t.todo),
                "component": t.component,
                "places": places.unwrap_or_default(),
            })
        })
        .collect();
    json!({
        "pages": pages,
        "folders": folders,
        "places": places,
        "files": files,
        "todos": lines,
        "component_todos": todos,
        "hidden_pins": notebook.hidden_pins,
    })
}

/// How many bytes base64 text stands for.
fn decoded_size(base64: &str) -> usize {
    let padding = base64.bytes().rev().take_while(|b| *b == b'=').count();
    (base64.len() / 4 * 3).saturating_sub(padding)
}

/// The first lines of a page as they read, three at most: its paragraphs,
/// lists and to-dos, without headings and what is no text.
fn first_lines(page: &Page) -> Vec<String> {
    use notebook::BlockKind;
    notebook::blocks(&page.text, page.has_todos())
        .iter()
        .filter(|b| {
            matches!(
                b.kind,
                BlockKind::Paragraph | BlockKind::ListItem | BlockKind::Todo | BlockKind::Note
            )
        })
        .map(|b| b.spans.iter().map(|s| s.text.as_str()).collect::<String>())
        .flat_map(|text| text.split('\n').map(str::to_owned).collect::<Vec<_>>())
        .filter(|line| !line.trim().is_empty())
        .take(3)
        .collect()
}

/// A page as it is listed: everything but its text (a pin that shows them
/// has its first lines).
fn page_json<K: Kernel>(doc: &Document<K>, page: &Page) -> Value {
    let todos = if page.has_todos() {
        notebook::todo_lines(&page.text)
    } else {
        Vec::new()
    };
    let count = |status: CommentStatus| {
        todos
            .iter()
            .filter(|t| t.id.is_some() && t.status == status)
            .count()
    };
    let mut value = json!({
        "id": page.name_id(),
        "name": page.name,
        "component": page.component,
        "folder": page.folder,
        "todos_page": page.todos,
        "open": count(CommentStatus::Open),
        "to_check": count(CommentStatus::Addressed),
        "done": count(CommentStatus::Resolved),
    });
    if let Some(pin) = &page.pin {
        let found = pin_now(doc, &pin.target);
        let mut shown = json!({
            "target": pin.target,
            "shows": pin.shows,
            "lost": found.is_err(),
        });
        match found {
            Ok(found) => {
                shown["label"] = json!(found.label);
                shown["places"] = json!(found.places);
            }
            Err(why) => {
                shown["places"] = json!(pin.place.into_iter().collect::<Vec<_>>());
                shown["error"] = json!(why);
            }
        }
        // The words beside the pin, where it shows them.
        if pin.shows == PinShows::FirstLines {
            shown["lines"] = json!(first_lines(page));
        }
        value["pin"] = shown;
    }
    value
}

/// A Named Place: its name, the reference behind it and where it is.
fn place_json<K: Kernel>(doc: &Document<K>, place: &NamedPlace) -> Value {
    let found = target_now(doc, &place.target);
    let mut value = json!({
        "id": place.name_id(),
        "name": place.name,
        "component": place.component,
        "target": place.target,
        "visible": !place.hidden,
        "lost": found.is_err(),
    });
    match found {
        Ok(found) => {
            value["label"] = json!(found.label);
            value["places"] = json!(found.places);
        }
        Err(why) => {
            value["places"] = json!(place.place.into_iter().collect::<Vec<_>>());
            value["error"] = json!(why);
        }
    }
    value
}

/// The `notebook_page` query: the page as it is listed with its `text`, `blocks` (how
/// it is shown formatted), `links` (one for each link of the text) and
/// `todos` (its lines). With `text`, as the page would be with that text,
/// nothing kept.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PageQuery {
    id: String,
    #[serde(default)]
    text: Option<String>,
    /// For the page's editor: `text` is as the user sees it, without the
    /// to-dos' markers, and the answer has `editor` in place of `blocks` and
    /// `pieces`. `"id": "instructions"` is then the Design Instructions.
    #[serde(default)]
    editor: bool,
    /// With `text`: the targets chosen for its links, as `edit_page` takes
    /// them.
    #[serde(default)]
    links: Vec<LinkIn>,
}

/// The id by which the editor asks for the Design Instructions, the first
/// page of the root's Notebook, which are kept where they always were.
const INSTRUCTIONS: &str = "instructions";

/// The `notebook_page` query of the page's editor: `text` without the
/// to-dos' markers, `lines` (what is shown of each line, with a to-do's
/// `todo` and whether it has a `pin`) and `links`.
fn page_in_editor<K: Kernel>(doc: &Document<K>, query: &PageQuery) -> Result<Value, ApiError> {
    if query.id == INSTRUCTIONS {
        let text = query
            .text
            .clone()
            .unwrap_or_else(|| doc.design_instructions().to_owned());
        let lines = notebook::marks(&text, false);
        return Ok(json!({"id": INSTRUCTIONS, "editor": {
            "text": text, "lines": lines, "links": [], "todos": false,
        }}));
    }
    let mut page = doc.page(&query.id)?.clone();
    if let Some(text) = &query.text {
        let text = notebook::tie_markers(&page.text, text);
        if text != page.text || !query.links.is_empty() {
            let content = PageContent {
                text: &text,
                links: &links_of(&query.links),
                files: &[],
                unmarked: true,
            };
            page.links = doc.tied_links(&query.id, &content)?;
            page.text = text;
        }
    }
    let shown = notebook::unmarked(&page.text);
    let mut lines = json!(notebook::marks(&shown, page.has_todos()));
    if page.has_todos() {
        for todo in notebook::todo_lines(&page.text) {
            let Some(id) = todo.id else { continue };
            let line = &mut lines[todo.line];
            line["todo"] = json!(id);
            let Ok(comment) = doc.comment(&format!("C{id}")) else {
                continue;
            };
            let component = todo_component(doc, id);
            let gone = component.is_some_and(|c| doc.assembly().component(c).is_none());
            line["pin"] = json!(if comment.orphaned || gone {
                "lost"
            } else if component.is_some() || comment.place.is_some() {
                "pinned"
            } else if comment.target.design {
                "none"
            } else {
                // A parameter, a CAM setup: about it, with no pin.
                "about"
            });
        }
    }
    let mut value = page_json(doc, &page);
    value["editor"] = json!({
        "text": shown,
        "lines": lines,
        "links": links_json(doc, &page),
        "todos": page.has_todos(),
    });
    Ok(value)
}

pub(crate) fn page<K: Kernel>(doc: &Document<K>, query: &PageQuery) -> Result<Value, ApiError> {
    if query.editor {
        return page_in_editor(doc, query);
    }
    let kept = doc.page(&query.id)?;
    let draft;
    let page = match &query.text {
        Some(text) if *text != kept.text || !query.links.is_empty() => {
            let mut changed = kept.clone();
            let content = PageContent {
                text,
                links: &links_of(&query.links),
                files: &[],
                unmarked: false,
            };
            changed.links = doc.tied_links(&query.id, &content)?;
            changed.text.clone_from(text);
            draft = changed;
            &draft
        }
        _ => kept,
    };
    let mut value = page_json(doc, page);
    value["text"] = json!(page.text);
    value["has_todos"] = json!(page.has_todos());
    value["properties"] = notebook::properties(&page.text)
        .into_iter()
        .map(|(name, value)| json!({"name": name, "value": value}))
        .collect();
    value["blocks"] = json!(notebook::blocks(&page.text, page.has_todos()));
    value["headings"] = notebook::headings(&page.text)
        .into_iter()
        .map(|h| h.text)
        .collect();
    value["links"] = links_json(doc, page);
    let todo = |t: &TodoLine| {
        json!({
            "id": t.id.map(|id| format!("C{id}")),
            "line": t.line,
            "lines": t.lines,
            "status": t.status,
            "text": t.text,
        })
    };
    value["todos"] = if page.has_todos() {
        notebook::todo_lines(&page.text).iter().map(todo).collect()
    } else {
        json!([])
    };
    value["pieces"] = pieces_json(doc, page);
    Ok(value)
}

/// The pieces of a page, each approved for assistants by itself: a run of
/// lines with its `text`, or a to-do with what its record says (`text`,
/// `author`, `attachments`), which is approved as the comment is.
fn pieces_json<K: Kernel>(doc: &Document<K>, page: &Page) -> Value {
    notebook::pieces(&page.text, page.has_todos())
        .into_iter()
        .map(|piece| {
            let record = piece
                .todo
                .and_then(|id| doc.comments().iter().find(|c| c.id == id));
            let mut value = json!({"line": piece.line, "lines": piece.lines});
            match record {
                Some(comment) => {
                    value["todo"] = json!(comment.name());
                    value["text"] = json!(comment.text);
                    value["author"] = json!(comment.author);
                    value["attachments"] = comment
                        .attachments
                        .iter()
                        .map(super::comments::attachment_json)
                        .collect();
                }
                None => value["text"] = json!(piece.text),
            }
            value
        })
        .collect()
}

/// The `notebook_pieces` query: `{"pages": [{"id", "name", "component",
/// "pieces"}], "files": [{"name", "sha256", "picture"}]}`, for the review of
/// what assistants may read. With `drawing`, only what its sheets show of the
/// pages placed on them.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PiecesQuery {
    #[serde(default)]
    drawing: Option<String>,
}

/// The pieces and the pictures on a drawing's sheets.
fn pieces_on<K: Kernel>(doc: &Document<K>, drawing: &str) -> Result<Value, ApiError> {
    let drawing = doc.find_drawing(drawing)?;
    let mut pages = Vec::new();
    let mut files = Vec::new();
    let notes = drawing.sheets.iter().flat_map(|s| &s.notes);
    for placed in notes.filter_map(|n| n.notebook_page.as_ref()) {
        // One that is gone shows nothing.
        let Ok(mut shown) = drawn_page(doc, placed, DecimalSeparator::default()) else {
            continue;
        };
        if let Some(pictures) = shown.files.as_array_mut() {
            files.append(pictures);
        }
        pages.push(json!({
            "id": format!("N{}", placed.page),
            "name": shown.name,
            "pieces": shown.pieces,
        }));
    }
    Ok(json!({"pages": pages, "files": files}))
}

pub(crate) fn pieces<K: Kernel>(doc: &Document<K>, query: &PiecesQuery) -> Result<Value, ApiError> {
    if let Some(drawing) = &query.drawing {
        return pieces_on(doc, drawing);
    }
    let notebook = doc.notebook();
    let pages: Vec<Value> = notebook
        .pages
        .iter()
        .map(|p| {
            json!({
                "id": p.name_id(),
                "name": p.name,
                "component": p.component,
                "pieces": pieces_json(doc, p),
            })
        })
        .collect();
    let files: Vec<Value> = notebook
        .files
        .iter()
        .map(|f| {
            json!({
                "id": format!("F{}", f.id),
                "name": f.name,
                "sha256": f.data.sha256(),
                "picture": notebook::is_picture(&f.name),
            })
        })
        .collect();
    Ok(json!({"pages": pages, "files": files}))
}

/// Each link of a page as it is now: `state` `found`, `value` (a property),
/// `several`, `missing` or `broken`; a found one's `target`, `kind` and
/// `label`; one shown in place its `value`; one that fits several items its
/// `candidates`.
fn links_json<K: Kernel>(doc: &Document<K>, page: &Page) -> Value {
    if page.links.is_empty() {
        return json!([]);
    }
    let items = doc.link_items();
    let texts = link_texts(&page.text);
    page.links
        .iter()
        .zip(&texts)
        .map(|(link, text)| {
            let line = page.text[..text.start].matches('\n').count();
            let start = page.text[..text.start].rfind('\n').map_or(0, |at| at + 1);
            let column = page.text[start..text.start].encode_utf16().count();
            let mut value =
                json!({"name": link.name, "embed": text.embed, "line": line, "column": column});
            let there = link
                .target
                .as_ref()
                .filter(|_| !link.broken)
                .filter(|t| doc.link_now(t) != LinkNow::Gone);
            if let Some(target) = there {
                value["state"] = json!("found");
                value["target"] = json!(target);
                value["kind"] = json!(kind_of(&items, target));
                value["label"] = json!(label_of(doc, target));
                if text.embed
                    && let Some(shown) = value_of(doc, target)
                {
                    value["value"] = json!(shown);
                }
                return value;
            }
            if link.broken || link.target.is_some() {
                value["state"] = json!("broken");
                return value;
            }
            let found = doc.find_link_in(&items, &link.name, page.component);
            if found.is_empty() {
                match property_of(doc, page.component, &link.name) {
                    Some(shown) => {
                        value["state"] = json!("value");
                        value["value"] = json!(shown);
                    }
                    None => value["state"] = json!("missing"),
                }
            } else {
                value["state"] = json!("several");
                value["candidates"] = found
                    .iter()
                    .filter_map(|t| items.iter().find(|i| i.target == *t))
                    .map(|i| item_json(doc, i))
                    .collect();
            }
            value
        })
        .collect()
}

fn kind_of(items: &[LinkItem], target: &LinkTarget) -> &'static str {
    items
        .iter()
        .find(|i| i.target == *target)
        .map_or("place", |i| i.kind)
}

/// What a link's target is called, for a person.
fn label_of<K: Kernel>(doc: &Document<K>, target: &LinkTarget) -> Option<String> {
    match (doc.link_now(target), target) {
        (LinkNow::Named(component, name), _) => Some(doc.whole_link_name(component, &name)),
        (_, LinkTarget::Item(item)) => target_now(doc, item).ok().map(|f| f.label),
        _ => None,
    }
}

/// A parameter's value, as a title block shows it.
fn value_of<K: Kernel>(doc: &Document<K>, target: &LinkTarget) -> Option<String> {
    value_in(doc, target, DecimalSeparator::default())
}

/// [`value_of`] with a drawing's decimal separator.
fn value_in<K: Kernel>(
    doc: &Document<K>,
    target: &LinkTarget,
    separator: DecimalSeparator,
) -> Option<String> {
    let LinkTarget::Item(item) = target else {
        return None;
    };
    doc.parameter_shown_text(item.parameter.as_deref()?, separator)
}

/// A property's value by its name, or by its component's and its own
/// (`Bracket/Mass`), as drawing texts fill it in.
fn property_of<K: Kernel>(
    doc: &Document<K>,
    component: ComponentUid,
    name: &str,
) -> Option<String> {
    property_in(doc, component, name, DecimalSeparator::default())
}

/// [`property_of`] with a drawing's decimal separator.
fn property_in<K: Kernel>(
    doc: &Document<K>,
    component: ComponentUid,
    name: &str,
    separator: DecimalSeparator,
) -> Option<String> {
    let value = |component: ComponentUid, key: &str| {
        doc.component_property_for_title(component, key.trim(), separator)
    };
    if let Some(found) = value(component, name) {
        return Some(found);
    }
    let (owner, key) = name.split_once('/')?;
    let mut owners = doc
        .assembly()
        .components
        .iter()
        .filter(|c| c.name.to_lowercase() == owner.trim().to_lowercase());
    let only = owners.next()?;
    owners
        .next()
        .is_none()
        .then(|| value(only.uid, key))
        .flatten()
}

/// Why a page has no section of a heading, in words.
pub(crate) fn no_section(why: NoSection, heading: &str) -> String {
    match why {
        NoSection::Gone => format!("the page has no heading {heading}"),
        NoSection::Several => format!(
            "the page has more than one heading {heading}: give them different words to show one \
             of their sections"
        ),
    }
}

/// A page, or a section of it, as a drawing's sheet shows it now.
pub(crate) struct DrawnPage {
    pub(crate) name: String,
    /// The headings of the whole page.
    pub(crate) headings: Vec<String>,
    pub(crate) content: DrawnContent,
    /// What it shows in place that is gone, or whose name fits several items.
    pub(crate) gone: Vec<String>,
    /// The pieces and the pictures shown, as the user approves them for
    /// assistants ([`pieces`]).
    pub(crate) pieces: Value,
    pub(crate) files: Value,
}

/// What stands on a sheet for something a page shows in place.
enum InPlace {
    Words(String),
    Picture(usize),
    /// Another item: its name, as the page has it.
    Name,
    Gone(String),
}

/// What a link shown in place (`![[…]]`) is on a sheet.
fn in_place<K: Kernel>(
    doc: &Document<K>,
    items: &[LinkItem],
    page: &Page,
    link: &PageLink,
    separator: DecimalSeparator,
) -> InPlace {
    let gone = || InPlace::Gone(link.name.clone());
    if let Some(target) = &link.target {
        if link.broken || doc.link_now(target) == LinkNow::Gone {
            return gone();
        }
        if let LinkTarget::File(id) = target {
            let mut files = doc.notebook().files.iter();
            return files
                .position(|f| f.id == *id && notebook::is_picture(&f.name))
                .map_or(InPlace::Name, InPlace::Picture);
        }
        return value_in(doc, target, separator).map_or(InPlace::Name, InPlace::Words);
    }
    if link.broken
        || !doc
            .find_link_in(items, &link.name, page.component)
            .is_empty()
    {
        return gone();
    }
    property_in(doc, page.component, &link.name, separator).map_or_else(gone, InPlace::Words)
}

/// The page a sheet's note shows, with every value and picture as it is now
/// and every link by its name; why there is none.
pub(crate) fn drawn_page<K: Kernel>(
    doc: &Document<K>,
    placed: &PlacedPage,
    separator: DecimalSeparator,
) -> Result<DrawnPage, String> {
    let page = doc
        .notebook()
        .pages
        .iter()
        .find(|p| p.id == placed.page)
        .ok_or("the page it shows is not in the design's Notebook")?;
    let lines = match &placed.section {
        Some(heading) => {
            notebook::section(&page.text, heading).map_err(|why| no_section(why, heading))?
        }
        None => 0..usize::MAX,
    };
    let items = if page.links.is_empty() {
        Vec::new()
    } else {
        doc.link_items()
    };
    let files = &doc.notebook().files;
    let mut blocks = notebook::blocks(&page.text, page.has_todos());
    blocks.retain(|b| lines.contains(&b.line));
    let mut gone: Vec<String> = Vec::new();
    let mut pictures: BTreeSet<usize> = BTreeSet::new();
    for block in &mut blocks {
        let cells = block.rows.iter_mut().flatten().flatten();
        for span in block.spans.iter_mut().chain(cells) {
            // Only a picture stays shown in place; the rest are words.
            let embed = std::mem::take(&mut span.embed);
            let (link, address) = (span.link.take(), span.address.take());
            if !embed {
                continue;
            }
            let shown = match (link.and_then(|i| page.links.get(i)), address) {
                (Some(link), _) => in_place(doc, &items, page, link, separator),
                // Nothing is loaded from the web.
                (None, Some(name)) if !name.contains("://") => files
                    .iter()
                    .position(|f| f.name == name && notebook::is_picture(&f.name))
                    .map_or(InPlace::Gone(name), InPlace::Picture),
                _ => InPlace::Name,
            };
            match shown {
                InPlace::Words(words) => span.text = words,
                InPlace::Picture(file) => {
                    span.embed = true;
                    span.address = Some(files[file].name.clone());
                    pictures.insert(file);
                }
                InPlace::Name => {}
                InPlace::Gone(name) => {
                    if !gone.contains(&name) {
                        gone.push(name);
                    }
                }
            }
        }
    }
    let mut pieces = pieces_json(doc, page);
    if let Some(pieces) = pieces.as_array_mut() {
        pieces.retain(|piece| {
            let number = |key: &str| piece[key].as_u64().unwrap_or(0) as usize;
            let first = number("line");
            first < lines.end && first + number("lines") > lines.start
        });
    }
    let shown: Vec<_> = pictures.iter().map(|i| &files[*i]).collect();
    Ok(DrawnPage {
        name: page.name.clone(),
        headings: notebook::headings(&page.text)
            .into_iter()
            .map(|h| h.text)
            .collect(),
        content: DrawnContent {
            blocks,
            pictures: shown
                .iter()
                .map(|f| (f.name.clone(), f.data.clone()))
                .collect(),
        },
        gone,
        pieces,
        files: shown
            .iter()
            .map(|f| json!({"name": f.name, "sha256": f.data.sha256()}))
            .collect(),
    })
}

/// The `linked_notebook` query: the pages of a linked component's own design,
/// read from its file, to be read only: `{"path", "pages": [{"id", "name",
/// "component", "folder", "todos_page", "text", "blocks", "links"}],
/// "files"}`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LinkedQuery {
    component: ComponentUid,
}

pub(crate) fn linked<K: Kernel>(doc: &Document<K>, query: &LinkedQuery) -> Result<Value, ApiError> {
    let read = doc.linked_notebook(query.component)?;
    let pages: Vec<Value> = read
        .pages
        .iter()
        .map(|linked| {
            let page = &linked.page;
            let links: Vec<Value> = page
                .links
                .iter()
                .zip(link_texts(&page.text))
                .zip(&linked.values)
                .map(|((link, text), value)| {
                    let state = match (&link.target, link.broken) {
                        (_, true) => "broken",
                        (Some(_), false) => "found",
                        (None, false) => "missing",
                    };
                    let mut shown = json!({"name": link.name, "embed": text.embed, "state": state});
                    if let (true, Some(value)) = (text.embed, value) {
                        shown["value"] = json!(value);
                    }
                    shown
                })
                .collect();
            json!({
                "id": page.name_id(),
                "name": page.name,
                "component": linked.component,
                "folder": page.folder,
                "todos_page": page.todos,
                "text": page.text,
                "blocks": notebook::blocks(&page.text, page.has_todos()),
                "editor": {
                    "text": notebook::unmarked(&page.text),
                    "lines": notebook::marks(&notebook::unmarked(&page.text), page.has_todos()),
                    "links": links.clone(),
                    "todos": page.has_todos(),
                },
                "links": links,
            })
        })
        .collect();
    let files: Vec<Value> = read
        .files
        .iter()
        .filter(|f| notebook::is_picture(&f.name))
        .map(|f| json!({"name": f.name, "data": f.data.base64()}))
        .collect();
    Ok(json!({"path": read.path, "pages": pages, "files": files}))
}

/// The `link_items` query: what the list behind `[[` and `@` offers from a
/// page of `component`, those whose name has every word of `text`; with
/// `at`, what is at that spot of the view.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ItemsQuery {
    #[serde(default)]
    text: String,
    #[serde(default)]
    component: Option<ComponentUid>,
    #[serde(default)]
    at: Option<Box<CommentTarget>>,
    #[serde(default)]
    limit: Option<usize>,
}

fn item_json<K: Kernel>(doc: &Document<K>, item: &LinkItem) -> Value {
    json!({
        "name": item.name,
        "whole": doc.whole_link_name(item.component, &item.name),
        "kind": item.kind,
        "component": item.component,
        "target": item.target,
    })
}

/// An item with the words that name it alone from a page of `component`:
/// `link`, none when another item has the whole name too.
fn offered<K: Kernel>(
    doc: &Document<K>,
    all: &[LinkItem],
    item: &LinkItem,
    component: ComponentUid,
) -> Value {
    let mut value = item_json(doc, item);
    let whole = doc.whole_link_name(item.component, &item.name);
    let alone = [&item.name, &whole]
        .into_iter()
        .find(|name| doc.find_link_in(all, name, component) == [item.target.clone()]);
    value["link"] = json!(alone.unwrap_or(&whole));
    value["alone"] = json!(alone.is_some());
    value
}

pub(crate) fn link_items<K: Kernel>(
    doc: &Document<K>,
    query: &ItemsQuery,
) -> Result<Value, ApiError> {
    let component = root(query.component);
    let all = doc.link_items();
    let mut items = all.clone();
    if let Some(at) = &query.at {
        at.kind().map_err(|e| ApiError(format!("at: {e}")))?;
        let here = spot(doc, at);
        items = here
            .iter()
            .filter_map(|t| all.iter().find(|i| i.target == *t).cloned())
            .collect();
    }
    let words: Vec<String> = query
        .text
        .split_whitespace()
        .map(str::to_lowercase)
        .collect();
    let named = |item: &LinkItem| {
        let whole = doc
            .whole_link_name(item.component, &item.name)
            .to_lowercase();
        words.iter().all(|w| whole.contains(w.as_str()))
    };
    items.retain(named);
    if query.at.is_none() {
        // Names that begin with the words first, then the page's own
        // component's.
        let typed = query.text.trim().to_lowercase();
        items.sort_by_key(|i| {
            let begins = i.name.to_lowercase().starts_with(&typed);
            (!begins, i.component != component)
        });
    }
    let total = items.len();
    items.truncate(query.limit.unwrap_or(LISTED));
    let listed: Vec<Value> = items
        .iter()
        .map(|i| offered(doc, &all, i, component))
        .collect();
    Ok(json!({"items": listed, "total": total}))
}

/// What is at a spot of the view: the feature that made the face or the
/// edge, the body and its component; the sketch, or the component a point is
/// in; Named Places there first.
fn spot<K: Kernel>(doc: &Document<K>, at: &CommentTarget) -> Vec<LinkTarget> {
    let item = |target: CommentTarget| LinkTarget::Item(Box::new(target));
    let feature = |uid| {
        item(CommentTarget {
            feature: Some(uid),
            ..CommentTarget::default()
        })
    };
    let normal = at.clone().normalized();
    let mut found: Vec<LinkTarget> = doc
        .notebook()
        .places
        .iter()
        .filter(|p| {
            p.target.face == normal.face
                && p.target.edge == normal.edge
                && p.target.vertex == normal.vertex
                && p.target.point == normal.point
                && p.target.body == normal.body
                && p.target.sketch == normal.sketch
                && normal.at.is_none()
        })
        .map(|p| LinkTarget::Place(p.id))
        .collect();
    if let Some(face) = &at.face {
        found.push(feature(face.feature));
    }
    if let Some(sketch) = at.sketch.or(at.feature) {
        found.push(feature(sketch));
    }
    let mut component = at.component;
    if let Some(body) = at.body {
        if at.face.is_none() {
            found.push(feature(body.feature));
        }
        found.push(item(CommentTarget {
            body: Some(body),
            ..CommentTarget::default()
        }));
        component = doc.body_component(body);
    } else if let Some(entry) = at.sketch.or(at.feature).and_then(|uid| doc.feature(uid)) {
        component = Some(entry.component);
    }
    if let Some(component) = component {
        found.push(LinkTarget::Component(component));
    }
    found
}

/// The `notebook_search` query: the lines of all pages that hold `text`,
/// whatever its upper and lower case.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SearchQuery {
    text: String,
    #[serde(default)]
    limit: Option<usize>,
}

pub(crate) fn search<K: Kernel>(doc: &Document<K>, query: &SearchQuery) -> Value {
    let wanted = query.text.trim().to_lowercase();
    let mut found = Vec::new();
    let mut total = 0usize;
    let limit = query.limit.unwrap_or(LISTED);
    if !wanted.is_empty() {
        for page in &doc.notebook().pages {
            let pieces = pieces_json(doc, page);
            let piece = |line: Option<usize>| {
                let line = line? as u64;
                pieces.as_array()?.iter().find(|p| {
                    let first = p["line"].as_u64().unwrap_or(0);
                    (first..first + p["lines"].as_u64().unwrap_or(0)).contains(&line)
                })
            };
            let mut add = |line: Option<usize>, text: &str| {
                total += 1;
                if found.len() < limit {
                    found.push(json!({
                        "page": page.name_id(),
                        "name": page.name,
                        "component": page.component,
                        "line": line,
                        "text": text,
                        // What MCP checks before an assistant reads it.
                        "piece": piece(line),
                    }));
                }
            };
            if page.name.to_lowercase().contains(&wanted) {
                add(None, &page.name);
            }
            for (i, line) in without_markers(page).split('\n').enumerate() {
                if line.to_lowercase().contains(&wanted) {
                    add(Some(i), line.trim());
                }
            }
        }
    }
    json!({"found": found, "total": total})
}

/// A page's text without the to-dos' markers, line by line the same.
pub(super) fn without_markers(page: &Page) -> String {
    let todos = notebook::todo_lines(&page.text);
    let mut marked = todos
        .iter()
        .filter_map(|t| Some((t.line, format!(" ^C{}", t.id?))))
        .peekable();
    let lines: Vec<&str> = page
        .text
        .split('\n')
        .enumerate()
        .map(|(i, line)| match marked.next_if(|(at, _)| *at == i) {
            Some((_, marker)) => line.trim_end().strip_suffix(&marker).unwrap_or(line),
            None => line,
        })
        .collect();
    lines.join("\n")
}

/// The `notebook_file` query: a picture or a file with its bytes, by its name
/// or the id `notebook_pieces` gives it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FileQuery {
    name: String,
}

pub(crate) fn file<K: Kernel>(doc: &Document<K>, query: &FileQuery) -> Result<Value, ApiError> {
    let name = query.name.trim();
    let file = doc
        .notebook()
        .files
        .iter()
        .find(|f| f.name == name || format!("F{}", f.id) == name)
        .ok_or_else(|| ApiError(format!("the Notebook has no file {name}")))?;
    Ok(json!({
        "name": file.name,
        "bytes": decoded_size(file.data.base64()),
        "sha256": file.data.sha256(),
        "picture": notebook::is_picture(&file.name),
        "program": notebook::is_program(&file.name),
        "data": file.data.base64(),
    }))
}
