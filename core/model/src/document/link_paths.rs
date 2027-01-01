// SPDX-License-Identifier: MIT
//! A linked design whose file is not where its link says (mitcad#7826):
//! which links those are, and a link's path set in place.
//!
//! A file renamed or moved outside MitCad leaves its link's path pointing
//! at nothing. [`Document::missing_links`] lists the linked components
//! whose file is followed but not there. [`Document::set_link_paths`]
//! (Locate Missing File, Resolve Missing Links) gives such links their
//! files again: only the path the component's link records changes, so the
//! component, its occurrences, its features and everything that uses them
//! stay, and there is no timeline feature. The file is then read as Update
//! Link reads it, in the same undo step: a file that is the same design
//! gives nothing, another design its bodies, with the items it would leave
//! broken held for a question first when asked.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};

use super::board_link::current_digest;
use super::component_options::{file_stem, part_def};
use super::components::{
    followed_link, followed_within, link_root, normalized, recorded_link_path, resolve_path,
};
use super::link_copies::link_back;
use super::link_updates::{LinksUpdated, PlannedLinks};
use super::{DocState, Document, ModelError, invalid};
use crate::build::SourceId;
use crate::ids::ComponentUid;
use crate::kernel::Kernel;
use crate::notice::FeatureError;

/// A linked component whose file is not there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingLink {
    pub component: ComponentUid,
    pub name: String,
    /// The link's path as the design saves it.
    pub path: String,
    /// The file it is followed to, where nothing is.
    pub file: PathBuf,
}

/// The file a linked component gets ([`Document::set_link_paths`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkPathChange {
    pub component: ComponentUid,
    /// Absolute, or relative to the design's folder.
    pub path: String,
}

/// A file a linked component may take ([`Document::check_link_path`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkPathCheck {
    /// The file, absolute and without `.` and `..`.
    pub file: PathBuf,
    /// The path the link would record, as an insert records it.
    pub path: String,
}

/// What [`Document::set_link_paths`] did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LinkPathsSet {
    /// The components whose link names another file now, with the path it
    /// records.
    pub links: Vec<(ComponentUid, String)>,
    /// What reading those files did, as Update Link says it; `held`: not
    /// made, because it would leave its `broken` items.
    pub done: LinksUpdated,
}

/// A link to change, checked.
struct Repoint {
    component: ComponentUid,
    /// The file the link named before.
    old: PathBuf,
    file: PathBuf,
    path: String,
}

impl<K: Kernel> Document<K> {
    /// The linked components (as [`Document::link_states`] lists them)
    /// whose file is followed but not there. No file is read. `base` is the
    /// design file's folder; left out, the folder the design was read from.
    pub fn missing_links(&self, base: Option<&Path>) -> Vec<MissingLink> {
        let mut links = self
            .state
            .assembly
            .components
            .iter()
            .filter(|c| c.library.is_none())
            .filter(|c| c.build.is_none() || self.state.options_part(c.uid).is_none())
            .filter_map(|c| Some((c, c.link.as_ref()?)))
            .peekable();
        if links.peek().is_none() {
            return Vec::new();
        }
        let Some(base) = self.link_base(base) else {
            return Vec::new();
        };
        let Some(root) = link_root(&base) else {
            return Vec::new();
        };
        // Each file is looked for once.
        let mut there: BTreeMap<PathBuf, bool> = BTreeMap::new();
        links
            .filter_map(|(c, link)| {
                let file = followed_within(&link.path, &base, &root).ok()?;
                let found = *there.entry(file.clone()).or_insert_with(|| file.is_file());
                (!found).then(|| MissingLink {
                    component: c.uid,
                    name: c.name.clone(),
                    path: link.path.clone(),
                    file,
                })
            })
            .collect()
    }

    /// The design files that link each of the files `missing` among those
    /// this design links, and those they link in turn (a linked subassembly
    /// that links the missing part itself): sorted, the design itself left
    /// out. The linked files are read.
    pub fn linked_designs_using(
        &self,
        missing: &[PathBuf],
        base: Option<&Path>,
    ) -> BTreeMap<PathBuf, Vec<PathBuf>> {
        let base = self.link_base(base);
        let mut users: BTreeMap<PathBuf, BTreeSet<PathBuf>> = BTreeMap::new();
        let mut queue: VecDeque<PathBuf> = self
            .state
            .assembly
            .components
            .iter()
            .filter(|c| c.library.is_none())
            .filter_map(|c| followed_link(&c.link.as_ref()?.path, base.as_deref()).ok())
            .collect();
        let mut seen: BTreeSet<PathBuf> = queue.iter().cloned().collect();
        while let Some(file) = queue.pop_front() {
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            let folder = file.parent().unwrap_or(Path::new("")).to_path_buf();
            for path in crate::file::linked_paths(&text) {
                let Ok(linked) = followed_link(&path, Some(&folder)) else {
                    continue;
                };
                if missing.contains(&linked) {
                    users
                        .entry(linked.clone())
                        .or_default()
                        .insert(file.clone());
                }
                if seen.insert(linked.clone()) {
                    queue.push_back(linked);
                }
            }
        }
        users
            .into_iter()
            .map(|(file, users)| (file, users.into_iter().collect()))
            .collect()
    }

    /// Whether the link of `component` can name the file `path` (absolute,
    /// or relative to `base`): a readable design (for a circuit board's
    /// link a board) in the design's project, which is not the open design
    /// `design` and does not link back to it. An error says why not.
    pub fn check_link_path(
        &self,
        component: ComponentUid,
        path: &str,
        base: Option<&Path>,
        design: Option<&Path>,
    ) -> Result<LinkPathCheck, ModelError> {
        let a = &self.state.assembly;
        if !a.exists(component) {
            return Err(invalid(format!("component {component} does not exist")));
        }
        let board = a
            .component(component)
            .filter(|c| c.library.is_none())
            .and_then(|c| c.link.as_ref())
            .map(|link| link.board.is_some())
            .ok_or_else(|| {
                invalid(
                    FeatureError::new(
                        "the component is not a linked design; only a design linked from a file \
                         has a file to locate",
                    )
                    .with_detail(format!(
                        "{} is not a linked design; only a design linked from a file has a file \
                         to locate",
                        a.name(component)
                    ))
                    .text(),
                )
            })?;
        let base = self.link_base(base).ok_or_else(|| {
            invalid(
                "the design is not saved yet, so its links have no folder to start from; save \
                 the design first",
            )
        })?;
        check_file(path, board, &base, design)
    }

    /// Gives the links of linked components their files again (Locate
    /// Missing File, Resolve Missing Links): each link's path is changed in
    /// place to that of its file, as an insert records it, and the file is
    /// read as Update Link reads it, all as one undo step. The components,
    /// their occurrences, features and names, and what uses them stay. A
    /// file whose design is the one the component took its bodies from
    /// changes nothing else. A file that [`Document::check_link_path`]
    /// refuses, or whose design cannot be taken, refuses them all.
    ///
    /// The drawing views, drawing book and assembly projections that name a
    /// file whose links all moved on, or that is not there any more, name
    /// the new one too.
    ///
    /// With `hold_if_breaking` a change that would leave items broken is not
    /// made: `done` lists them, `held` set.
    pub fn set_link_paths(
        &mut self,
        changes: &[LinkPathChange],
        base: Option<&Path>,
        design: Option<&Path>,
        hold_if_breaking: bool,
    ) -> Result<LinkPathsSet, ModelError> {
        let base = self.link_base(base);
        let wanted = self.links_to_change(changes, base.as_deref(), design)?;
        if wanted.is_empty() {
            return Ok(LinkPathsSet {
                links: Vec::new(),
                done: LinksUpdated {
                    messages: vec!["Every link names its file already".to_owned()],
                    ..LinksUpdated::default()
                },
            });
        }
        let mut repointed = self.state_to_edit();
        repoint(&mut repointed, &wanted, base.as_deref());
        // Read as Update Link reads the links of the design whose paths are
        // changed: the state is this one's only while it is planned.
        let kept = std::mem::replace(&mut self.state, repointed);
        let planned = self.plan_links(
            &|c| wanted.iter().any(|w| w.component == c),
            base.as_deref(),
            None,
        );
        let repointed = std::mem::replace(&mut self.state, kept);
        let PlannedLinks { mut done, ready } = planned?;
        let (mut next, more) = ready.unwrap_or((repointed, Vec::new()));
        for change in &wanted {
            // A file whose design could not be taken left the component as
            // it was; the lines say why.
            let taken = next
                .assembly
                .component(change.component)
                .and_then(|c| c.link.as_ref())
                .is_some_and(|link| {
                    current_digest(&change.file, link).is_ok_and(|now| now == link.digest)
                });
            if !taken {
                return Err(invalid(if done.messages.is_empty() {
                    "the design of the chosen file could not be taken".to_owned()
                } else {
                    done.messages.join("; ")
                }));
            }
        }
        rename_kept_sources(&mut next, &wanted, &done.updated);
        let links: Vec<(ComponentUid, String)> = wanted
            .iter()
            .map(|w| (w.component, w.path.clone()))
            .collect();
        if hold_if_breaking && !done.broken.is_empty() {
            done.held = true;
            return Ok(LinkPathsSet { links, done });
        }
        for change in &wanted {
            if !done.updated.contains(&change.component) {
                let name = self.state.assembly.name(change.component);
                done.messages
                    .push(format!("{name} is linked to {} now", change.path));
            }
        }
        let label = match wanted.as_slice() {
            [one] => format!(
                "Locate Missing File {}",
                self.state.assembly.name(one.component)
            ),
            _ => "Resolve Missing Links".to_owned(),
        };
        let more = self.apply(|state| {
            *state = next;
            Ok((label, more))
        })?;
        done.messages.extend(more);
        Ok(LinkPathsSet { links, done })
    }

    /// The changes that name another file than the links do now, each
    /// checked (part of `set_link_paths`).
    fn links_to_change(
        &self,
        changes: &[LinkPathChange],
        base: Option<&Path>,
        design: Option<&Path>,
    ) -> Result<Vec<Repoint>, ModelError> {
        let mut wanted: Vec<Repoint> = Vec::new();
        let mut given = BTreeSet::new();
        for change in changes {
            if !given.insert(change.component) {
                return Err(invalid(format!(
                    "component {} is given two files; give it one",
                    change.component
                )));
            }
            let check = self.check_link_path(change.component, &change.path, base, design)?;
            let Some(link) = self
                .state
                .assembly
                .component(change.component)
                .and_then(|c| c.link.as_ref())
            else {
                continue;
            };
            let old = absolute(&link.path, base).unwrap_or_else(|| PathBuf::from(&link.path));
            if old == check.file && link.path == check.path {
                continue;
            }
            wanted.push(Repoint {
                component: change.component,
                old,
                file: check.file,
                path: check.path,
            });
        }
        Ok(wanted)
    }
}

/// A path made absolute and without `.` and `..`.
fn absolute(path: &str, base: Option<&Path>) -> Option<PathBuf> {
    std::path::absolute(resolve_path(path, base))
        .ok()
        .map(|p| normalized(&p))
}

/// [`Document::check_link_path`] for the file alone; `board`: the link is a
/// circuit board's.
fn check_file(
    path: &str,
    board: bool,
    base: &Path,
    design: Option<&Path>,
) -> Result<LinkPathCheck, ModelError> {
    // In words; which file it is goes to the agents' detail.
    let refused = |words: &str, detail: String| {
        Err(invalid(FeatureError::new(words).with_detail(detail).text()))
    };
    let Some(file) = absolute(path, Some(base)) else {
        return refused(
            "the path of the chosen file cannot be read",
            format!("cannot resolve {path}"),
        );
    };
    let shown = file.display();
    if !file.is_file() {
        return refused(
            "the chosen file is not there",
            format!("{shown} is not a file"),
        );
    }
    if followed_link(&file.to_string_lossy(), Some(base)).is_err() {
        return refused(
            "the chosen file is outside the project, so the link would not be followed; move it \
             into the project first",
            format!("{shown} is outside the project of {}", base.display()),
        );
    }
    let text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) => {
            return refused(
                if board {
                    "the chosen file is not a circuit board that can be read"
                } else {
                    "the chosen file is not a MitCad design that can be read"
                },
                format!("cannot read {shown}: {e}"),
            );
        }
    };
    if board {
        if !text
            .trim_start_matches('\u{feff}')
            .trim_start()
            .starts_with("(kicad_pcb")
        {
            return refused(
                "the chosen file is not a circuit board that can be read",
                format!("{shown} is not a board file"),
            );
        }
    } else {
        // Before it is read as a design: this one is said to be itself also
        // while its file is behind.
        if let Some(design) = design
            && let Some(chain) = link_back(&file.to_string_lossy(), None, design)?
        {
            let detail = chain
                .iter()
                .map(|f| f.display().to_string())
                .collect::<Vec<_>>()
                .join(" > ");
            return refused(
                if chain.len() == 1 {
                    "the chosen file is this design: a design cannot be a component of itself"
                } else {
                    "the chosen file links this design, so this design would become a component \
                     of itself"
                },
                detail,
            );
        }
        if let Err(e) = crate::file::load_state_at(&text, &file) {
            return refused(
                "the chosen file is not a MitCad design that can be read",
                format!("{shown}: {e}"),
            );
        }
    }
    let path = recorded_link_path(&file.to_string_lossy(), &file, Some(base));
    Ok(LinkPathCheck { file, path })
}

/// Changes the paths of the links `wanted` in `state`, and of what names
/// their old files beside the components, where that file is gone or no
/// component links it any more.
fn repoint(state: &mut DocState, wanted: &[Repoint], base: Option<&Path>) {
    for change in wanted {
        if let Some(link) = state
            .assembly
            .component_mut(change.component)
            .and_then(|c| c.link.as_mut())
        {
            link.path.clone_from(&change.path);
        }
    }
    let still: BTreeSet<PathBuf> = state
        .assembly
        .components
        .iter()
        .filter(|c| c.library.is_none())
        .filter_map(|c| absolute(&c.link.as_ref()?.path, base))
        .collect();
    let left: Vec<&Repoint> = wanted
        .iter()
        .filter(|w| w.old != w.file && (!w.old.is_file() || !still.contains(&w.old)))
        .collect();
    if left.is_empty() {
        return;
    }
    state.for_each_path_beside_links(&mut |path: &mut String| {
        if path.is_empty() {
            return;
        }
        if let Some(file) = absolute(path, base)
            && let Some(change) = left.iter().find(|w| w.old == file)
        {
            path.clone_from(&change.path);
        }
    });
}

/// A design linked with options keeps its file's design as a source named
/// by the file. One whose file is unchanged under its new name (it is not
/// among `updated`, which keep a new source) keeps that source, which is
/// named by the file now, so that another insert of the file shares it;
/// not while a component whose link stays uses it too.
fn rename_kept_sources(state: &mut DocState, wanted: &[Repoint], updated: &[ComponentUid]) {
    let source_of = |state: &DocState, component: ComponentUid| -> Option<SourceId> {
        let c = state.assembly.component(component)?;
        if let Some(options) = c
            .link
            .as_ref()
            .and_then(|l| l.tree.as_ref())
            .and_then(|t| t.options.as_ref())
        {
            return Some(options.source);
        }
        let part = state.options_part(component)?;
        part_def(state, part).ok().map(|def| def.source)
    };
    let users: Vec<(ComponentUid, SourceId)> = state
        .assembly
        .components
        .iter()
        .filter_map(|c| Some((c.uid, source_of(state, c.uid)?)))
        .collect();
    for change in wanted.iter().filter(|w| !updated.contains(&w.component)) {
        let Some((_, source)) = users.iter().find(|(c, _)| *c == change.component) else {
            continue;
        };
        let all_follow = users.iter().filter(|(_, s)| s == source).all(|(c, _)| {
            wanted
                .iter()
                .any(|w| w.component == *c && w.path == change.path)
        });
        if !all_follow {
            continue;
        }
        if let Some(source) = state.library_sources.get_mut(*source) {
            let stem = file_stem(&change.path);
            source.library.path.clone_from(&change.path);
            source.library.component.clone_from(&stem);
            source.name = stem;
        }
    }
}
