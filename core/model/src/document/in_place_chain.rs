// SPDX-License-Identifier: MIT
//! Which design's file a linked component is edited in (mitcad#7205, GitHub
//! mitcad/Mitcad#1998): Edit in Place and Open Linked Design of a component
//! inside a design linked with its components.
//!
//! The component may be the linked design's own (a sub-assembly of it,
//! mitcad#3657): that design's file is edited with the component active. Or
//! the linked design links it in turn from a file of its own, where alone
//! it changes. A link tree does not say so (it keeps a component's uid in
//! the design, not that component's link), so the linked design's file is
//! read and the link found there followed, and so on to the design that
//! owns the component ([`Document::in_place_chain`]). Each relative link is
//! followed from the folder of the design that has it. Every step goes at
//! least one occurrence down the component's path, so the chain ends, also
//! in designs that link one another in a circle.
//!
//! When the edit is done, the holder reads the outermost linked design, whose
//! file still has the bodies its own links had when it was saved. So the
//! designs between are updated in memory, from the innermost out
//! ([`Document::outer_design_with_edit`]): each takes the one below it as
//! its Update Link would. Their files are not written: each takes the edit
//! when it is next opened or updated, and its link counts as changed until
//! it is saved.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::components::{NotFollowed, file_label, followed_link, normalized};
use super::design_digest::digest_now;
use super::link_rebuilds::{ThroughLinks, taken_beyond};
use super::link_updates::LinkRead;
use super::{DocState, Document, ModelError, invalid};
use crate::assembly::ExternalLink;
use crate::ids::{ComponentUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::transform::Transform;

/// What a chain of links is followed for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Follow {
    /// To edit the design in place: a level that cannot be followed is an
    /// error that names its file and says why.
    Edit,
    /// To take the edit back: as far as the chain goes now. The edit may
    /// have taken the component itself out of its design.
    Take,
    /// To open the design: as far as the chain goes, also through designs
    /// linked with options or shown by an envelope, which open as any
    /// other.
    Open,
}

/// A design of the chain, read from its file.
pub(super) struct ChainDesign {
    pub text: String,
    pub state: DocState,
}

/// One link of the chain: `component` of the design before it (of the
/// holder, for the first) is linked from `file`.
pub(super) struct ChainLink {
    pub component: ComponentUid,
    pub link: ExternalLink,
    pub file: Result<PathBuf, NotFollowed>,
    /// The design in `file`, when following the chain read it.
    pub design: Option<ChainDesign>,
}

/// The links from the holder to the design that owns a component.
pub(super) struct InPlaceChain {
    /// The outermost link first; never empty. The last one's design is the
    /// one edited.
    pub links: Vec<ChainLink>,
    /// The edited design's own component to make active; None: its root.
    pub inner: Option<ComponentUid>,
    /// Where the holder has the edited design, when a design it links links
    /// that: from the holder's root along the component's first path.
    pub nested: Option<Vec<OccurrenceUid>>,
    /// Followed all the way to the design that owns the component.
    pub complete: bool,
}

impl InPlaceChain {
    /// The link of the design edited.
    pub fn last(&self) -> &ChainLink {
        self.links.last().expect("a chain has a link")
    }

    /// The holder's component that stands for the design edited.
    pub fn edited(&self, holder: &DocState) -> ComponentUid {
        self.nested
            .as_ref()
            .and_then(|path| path.last())
            .and_then(|o| holder.assembly.occurrence(*o))
            .map_or(self.links[0].component, |o| o.component)
    }
}

/// Where Edit in Place or Open Linked Design of a component goes
/// ([`Document::in_place_target`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InPlaceTarget {
    /// The holder's component that stands for the design.
    pub component: ComponentUid,
    /// The design's file; it need not be there.
    pub file: PathBuf,
    /// The files of the linked designs it is linked through, the outermost
    /// first; empty for a design the holder links itself.
    pub through: Vec<PathBuf>,
}

impl DocState {
    /// The link of a component that may be edited in place (mitcad#2321): a
    /// design linked from a file, shown in full; for a component inside a
    /// design linked with its components (mitcad#2209), that design's link
    /// (mitcad#3657). Refused with the reason in words for anything else: a
    /// library part, a design linked with options (its options are its own)
    /// and one shown by its envelope.
    pub(super) fn in_place_link(
        &self,
        component: ComponentUid,
    ) -> Result<&ExternalLink, ModelError> {
        let a = &self.assembly;
        if !a.exists(component) || component.is_root() {
            return Err(invalid(format!(
                "{} is not a linked design; only a design linked from a file is edited in place",
                a.name(component)
            )));
        }
        let name = a.name(component);
        // A component inside a design linked with its components: that
        // design is edited, with the component active (mitcad#3657).
        if let Some(linked) = a.linked_in(component).filter(|l| *l != component) {
            let gone = a
                .component(linked)
                .and_then(|c| c.link.as_ref())
                .and_then(|l| l.tree.as_ref())
                .is_some_and(|tree| {
                    tree.components
                        .iter()
                        .filter(|c| c.component == component)
                        .all(|c| c.gone)
                });
            if gone {
                return Err(gone_from(&name, &a.name(linked)));
            }
            return self.in_place_link(linked);
        }
        let def = a.component(component).expect("exists");
        let Some(link) = def.link.as_ref() else {
            return Err(invalid(format!(
                "{name} is not a linked design; only a design linked from a file is edited in place"
            )));
        };
        if def.library.is_some() {
            return Err(invalid(format!(
                "{name} is a library part; it changes only in its library"
            )));
        }
        // A board changes in its own file (mitcad#2648).
        if link.board.is_some() {
            return Err(invalid(format!(
                "{name} is a linked circuit board; it changes in its board file, and Update Link \
                 reads it again"
            )));
        }
        if self.options_part(component).is_some()
            || link
                .tree
                .as_ref()
                .is_some_and(|tree| tree.options.is_some())
        {
            return Err(invalid(format!(
                "{name} is linked with options; change the placement options, or open the shared source design"
            )));
        }
        if link.envelope.is_some() {
            return Err(invalid(format!(
                "{name} is shown by its envelope; show it in full first"
            )));
        }
        Ok(link)
    }

    /// The component of this design whose link brings `component` in:
    /// itself, or the design linked with its components that holds it
    /// (mitcad#3657).
    pub(super) fn in_place_holder(&self, component: ComponentUid) -> ComponentUid {
        let a = &self.assembly;
        let mut at = component;
        // A tree never holds its own component; bounded all the same.
        for _ in 0..64 {
            match a.linked_in(at) {
                Some(linked) if linked != at => at = linked,
                _ => break,
            }
        }
        at
    }

    /// The link that brings `component` into this design, with the
    /// component that has it, to be followed; None when the component is
    /// this design's own. A link that is not followed is an error when the
    /// design is to be edited, and ends the chain when it is to be opened.
    fn link_to_follow(
        &self,
        component: ComponentUid,
        follow: Follow,
    ) -> Result<Option<(ComponentUid, ExternalLink)>, ModelError> {
        let holder = self.in_place_holder(component);
        let Some(def) = self.assembly.component(holder) else {
            return Ok(None);
        };
        let Some(link) = def.link.as_ref() else {
            return Ok(None);
        };
        if follow == Follow::Open {
            let opens = def.library.is_none() && link.board.is_none();
            return Ok(opens.then(|| (holder, link.clone())));
        }
        self.in_place_link(component)
            .map(|link| Some((holder, link.clone())))
    }
}

/// A component its linked design no longer has.
fn gone_from(name: &str, design: &str) -> ModelError {
    invalid(format!(
        "{name} is no longer in the design of {design}; Update Link reads it again"
    ))
}

/// The design's own component that `component` of its link tree stands for.
fn source_in(link: &ExternalLink, component: ComponentUid) -> Option<ComponentUid> {
    link.tree
        .as_ref()?
        .components
        .iter()
        .find(|c| c.component == component && !c.gone)
        .map(|c| c.source)
}

/// The design at `file`, linked as `link`; `name` says whose it is in the
/// errors.
fn read_design(name: &str, link: &ExternalLink, file: &Path) -> Result<ChainDesign, ModelError> {
    let text = std::fs::read_to_string(file)
        .map_err(|e| invalid(format!("{name}: cannot read {} ({e})", link.path)))?;
    let (state, _) = crate::file::load_state_at(&text, file)
        .map_err(|e| invalid(format!("{name}: {} cannot be read ({e})", link.path)))?;
    Ok(ChainDesign { text, state })
}

/// A component looked for in the design a link reads.
struct Inside {
    /// The component's uid there.
    source: ComponentUid,
    /// The link that brings it in there, None when the design owns it: the
    /// component linked, its link, and the rest of the path to `source`.
    next: Option<(ComponentUid, ExternalLink, Vec<ComponentUid>)>,
}

/// Reads the design that `holder` of `state` is linked from (`link`, at
/// `file`) and finds `at`, a component of its link tree, in it. `route` is
/// the components on the path to `at` in `state`, or the end of it.
fn look_inside(
    state: &DocState,
    (holder, link, file): (ComponentUid, &ExternalLink, &Result<PathBuf, NotFollowed>),
    at: ComponentUid,
    route: &[ComponentUid],
    follow: Follow,
) -> Result<(ChainDesign, Inside), ModelError> {
    let a = &state.assembly;
    let name = a.name(holder);
    let file = match file {
        Ok(file) => file,
        Err(why) => return Err(invalid(format!("{name}: {}", why.problem()))),
    };
    let gone = || gone_from(&a.name(at), &name);
    let design = read_design(&name, link, file)?;
    let source = source_in(link, at)
        .filter(|c| design.state.assembly.exists(*c))
        .ok_or_else(gone)?;
    let followed = design
        .state
        .link_to_follow(source, follow)
        .map_err(|e| invalid(format!("in {}, {e}", file_label(&link.path))))?;
    let Some((next, next_link)) = followed else {
        return Ok((design, Inside { source, next: None }));
    };
    // The rest of the path, as the linked design has it. (It leaves out the
    // one component a linked one may stand for, mitcad#2429: never linked.)
    let rest: Vec<ComponentUid> = route
        .iter()
        .position(|c| *c == holder)
        .and_then(|i| {
            route[i + 1..]
                .iter()
                .map(|c| source_in(link, *c))
                .collect::<Option<Vec<_>>>()
        })
        .filter(|rest| rest.contains(&next))
        .ok_or_else(gone)?;
    let next = Some((next, next_link, rest));
    Ok((design, Inside { source, next }))
}

impl<K: Kernel> Document<K> {
    /// The links from this design to the one that owns `clicked`, a linked
    /// component or one inside a design linked with its components. The
    /// files between are read, a linked component's own is not. `base` is
    /// this design's folder. Refused, whatever it is followed for, when
    /// `clicked` has no link that can be followed here.
    pub(super) fn in_place_chain(
        &self,
        clicked: ComponentUid,
        base: Option<&Path>,
        follow: Follow,
    ) -> Result<InPlaceChain, ModelError> {
        let a = &self.state.assembly;
        let Some((mut holder, mut link)) = self.state.link_to_follow(clicked, follow)? else {
            self.state.in_place_link(clicked)?;
            return Err(invalid(format!(
                "{} is not a linked design",
                a.name(clicked)
            )));
        };
        let mut folder = base
            .map(Path::to_path_buf)
            .or_else(|| self.source_directory())
            .or_else(|| self.link_folder(&link.path));
        let path = crate::links::first_path(a, clicked, None).unwrap_or_default();
        let mut route: Vec<ComponentUid> = path
            .iter()
            .filter_map(|o| a.occurrence(*o).map(|o| o.component))
            .collect();
        // How much of the path leads to the design looked at.
        let mut depth = 0;
        let mut at = clicked;
        let mut links: Vec<ChainLink> = Vec::new();
        let (inner, complete) = loop {
            let file = followed_link(&link.path, folder.as_deref());
            depth += route.iter().position(|c| *c == holder).map_or(0, |i| i + 1);
            let mut found = ChainLink {
                component: holder,
                link,
                file,
                design: None,
            };
            if holder == at {
                links.push(found);
                break (None, true);
            }
            let state = links
                .last()
                .and_then(|l| l.design.as_ref())
                .map_or(&self.state, |d| &d.state);
            let step = look_inside(
                state,
                (holder, &found.link, &found.file),
                at,
                &route,
                follow,
            );
            match step {
                Err(e) if follow == Follow::Edit => return Err(e),
                Err(_) => {
                    links.push(found);
                    break (None, false);
                }
                Ok((design, inside)) => {
                    folder = found
                        .file
                        .as_ref()
                        .ok()
                        .and_then(|f| f.parent())
                        .map(Path::to_path_buf);
                    found.design = Some(design);
                    links.push(found);
                    let Some((next, next_link, rest)) = inside.next else {
                        break (Some(inside.source), true);
                    };
                    (holder, link, route, at) = (next, next_link, rest, inside.source);
                }
            }
        };
        let nested = (links.len() > 1).then(|| path[..depth.min(path.len())].to_vec());
        Ok(InPlaceChain {
            links,
            inner,
            nested,
            complete,
        })
    }

    /// The design whose file Edit in Place of `component` edits, or, with
    /// `open`, Open Linked Design opens (mitcad#7205): the one the component
    /// is linked from, or, for a component inside a design linked with its
    /// components, the one that owns it there, through as many linked
    /// designs as it takes. To edit it, a level that cannot be followed is
    /// refused with its file and the reason; to open one, the last design
    /// that could be followed is given. `base` is this design's folder; left
    /// out, the folder it was read from.
    pub fn in_place_target(
        &self,
        component: ComponentUid,
        base: Option<&Path>,
        open: bool,
    ) -> Result<InPlaceTarget, ModelError> {
        let follow = if open { Follow::Open } else { Follow::Edit };
        let chain = self.in_place_chain(component, base, follow)?;
        let (last, before) = chain.links.split_last().expect("a chain has a link");
        let through: Vec<PathBuf> = before
            .iter()
            .filter_map(|l| l.file.as_ref().ok().cloned())
            .collect();
        let file = match &last.file {
            Ok(file) => file.clone(),
            // Opening it follows no link: the file is the user's to open.
            Err(NotFollowed::Outside) if open => {
                let folder = through
                    .last()
                    .and_then(|f| f.parent().map(Path::to_path_buf))
                    .or_else(|| base.map(Path::to_path_buf))
                    .or_else(|| self.source_directory())
                    .unwrap_or_default();
                normalized(&folder.join(&last.link.path))
            }
            Err(why) => {
                let label = file_label(&last.link.path);
                return Err(invalid(format!("{label}: {}", why.problem())));
            }
        };
        Ok(InPlaceTarget {
            component: chain.edited(&self.state),
            file,
            through,
        })
    }

    /// The file of the design that `component` stands for in this design,
    /// and where the component lies in that design's root (the placement of
    /// its one component, mitcad#2429): a linked component's, or that of one
    /// a linked design links in turn (mitcad#7205). None for any other.
    #[doc(hidden)]
    pub fn in_place_design(&self, component: ComponentUid) -> Option<(Option<PathBuf>, Transform)> {
        let own = self.state.assembly.component(component)?.link.clone();
        let (link, file) = match own {
            Some(link) => {
                let file = followed_link(&link.path, self.source_directory().as_deref()).ok();
                (link, file)
            }
            None => {
                let mut chain = self
                    .in_place_chain(component, None, Follow::Open)
                    .ok()
                    .filter(|c| c.complete && c.inner.is_none())?;
                let last = chain.links.pop()?;
                (last.link, last.file.ok())
            }
        };
        let placed = link
            .tree
            .as_ref()
            .and_then(|t| t.top)
            .map_or(Transform::IDENTITY, |t| t.placement);
        Some((file, placed))
    }

    /// The outermost design of `links` as its file has it, but with the
    /// innermost one, edited and saved, in it (mitcad#7205): each design
    /// between takes the next one's bodies in memory, as its Update Link
    /// would, and no file is written. The answer is the outermost file's
    /// text, the design and what it took beyond the file (mitcad#8165); None when a design could not take the next one,
    /// with why in `messages`.
    pub(super) fn outer_design_with_edit(
        &self,
        mut links: Vec<ChainLink>,
        messages: &mut Vec<String>,
    ) -> Result<Option<(String, DocState, ThroughLinks)>, ModelError> {
        let Some(edited) = links.pop() else {
            return Ok(None);
        };
        let label = file_label(&edited.link.path);
        let mut below = edited
            .file
            .map_err(|why| invalid(format!("{label}: {}", why.problem())))?;
        let ChainDesign {
            mut text,
            mut state,
        } = match edited.design {
            Some(design) => design,
            None => read_design(&label, &edited.link, &below)?,
        };
        let mut through = ThroughLinks::new();
        while let Some(outer) = links.pop() {
            // Every link but the last was followed into its design.
            let (Ok(file), Some(design)) = (outer.file, outer.design) else {
                return Ok(None);
            };
            let saved = design.state.clone();
            let taken = self.design_with_link_taken(
                design.state,
                &file,
                (&below, &text, &state, &through),
                messages,
            )?;
            let Some(taken) = taken else {
                return Ok(None);
            };
            through = taken_beyond(&saved, &taken);
            (below, text, state) = (file, design.text, taken);
        }
        Ok(Some((text, state, through)))
    }

    /// The design `outer` of `file` with every component it links from
    /// `below` updated to that design (its file, text and definition, and what
    /// it took beyond the file, mitcad#8165).
    fn design_with_link_taken(
        &self,
        outer: DocState,
        file: &Path,
        (below, text, source, through): (&Path, &str, &DocState, &ThroughLinks),
        messages: &mut Vec<String>,
    ) -> Result<Option<DocState>, ModelError> {
        // What the file keeps of its edges goes to the document's cache.
        let edges = (
            Arc::clone(&outer.found_edges),
            Arc::clone(&outer.edge_places),
        );
        let mut design = self.design_beside(outer, file)?;
        let linked: Vec<ComponentUid> = design
            .state
            .assembly
            .components
            .iter()
            .filter(|c| c.library.is_none() && design.state.options_part(c.uid).is_none())
            .filter(|c| {
                c.link.as_ref().is_some_and(|l| {
                    l.board.is_none()
                        && followed_link(&l.path, file.parent()).is_ok_and(|f| f == below)
                })
            })
            .map(|c| c.uid)
            .collect();
        let taken = design.plan_taken_design(
            &linked,
            below,
            text,
            Ok(source.clone()),
            messages,
            &|_| None,
        )?;
        let Some((mut next, more)) = taken else {
            return Ok(None);
        };
        messages.extend(more);
        for component in &linked {
            next.set_link_through(*component, through.clone());
        }
        design.replace_quietly(next)?;
        design.name_new_bodies();
        let mut state = std::mem::take(&mut design.state);
        (state.found_edges, state.edge_places) = edges;
        Ok(Some(state))
    }

    /// The design `state` of `file` as a document of its own beside this one,
    /// not evaluated: with this one's result store and monitor, its links
    /// followed from its folder.
    pub(super) fn design_beside(
        &self,
        state: DocState,
        file: &Path,
    ) -> Result<Document<K>, ModelError> {
        let label = file_label(&file.to_string_lossy());
        let Some(kernel) = self.kernel.fork() else {
            return Err(invalid(format!(
                "{label} cannot be updated beside this design"
            )));
        };
        let mut design = Document::from_state(kernel, state);
        design.cache.store = self
            .cache
            .store
            .clone()
            .map(|store| store.with_label(&label));
        design.monitor = self.monitor.clone();
        if let Some(folder) = file.parent() {
            design.set_source_directory(folder);
        }
        Ok(design)
    }

    /// This design's definition with `components` updated from their linked
    /// design, read from `resolved` as `text` and `source`, as Update Link
    /// updates them, and the lines of applying it; None when none of them
    /// took anything. What the reading says goes to `messages`, `taken` (by
    /// the component's name) in place of a line that says the component is
    /// updated from its file.
    pub(super) fn plan_taken_design(
        &mut self,
        components: &[ComponentUid],
        resolved: &Path,
        text: &str,
        source: Result<DocState, ModelError>,
        messages: &mut Vec<String>,
        taken: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Option<(DocState, Vec<String>)>, ModelError> {
        let mut trees = Vec::new();
        let mut updates = Vec::new();
        let mut linked = Vec::new();
        let mut policies = Vec::new();
        let mut given = Vec::new();
        for &component in components {
            let Some(def) = self.state.assembly.component(component) else {
                continue;
            };
            let Some(link) = def.link.clone() else {
                continue;
            };
            let name = self.state.assembly.name(component);
            let updated_from = format!("{name} is updated from {}", link.path);
            let digest = digest_now(&link.digest, text);
            if let Ok(design) = &source {
                // The design's properties as edited (mitcad#4504): its
                // root's, or its one component's.
                if link.board.is_none() && link.parts.is_none() {
                    let top = super::link_tree::single_component(design)
                        .map_or(ComponentUid::ROOT, |top| top.component);
                    linked.push((
                        component,
                        super::linked_properties::design_properties(design, top),
                    ));
                }
                // And its design policy (mitcad#6600).
                policies.extend(self.policy_to_take(
                    design,
                    component,
                    &link,
                    digest != link.digest,
                )?);
                // And its user parameters, linked as a skeleton
                // (mitcad#6566).
                given.push((
                    component,
                    super::linked_parameters::design_parameters(design, text),
                ));
            }
            let read = LinkRead {
                component,
                source: source.clone(),
                resolved,
                digest,
                once: false,
            };
            let mut lines = Vec::new();
            self.read_linked_design(link, read, &mut lines, &mut trees, &mut updates)?;
            messages.extend(lines.into_iter().filter_map(|line| {
                if line == updated_from {
                    taken(&name)
                } else {
                    Some(line)
                }
            }));
        }
        if updates.is_empty() && trees.is_empty() {
            return Ok(None);
        }
        let mut next = self.state_to_edit();
        super::link_updates::apply_link_updates(&mut next, updates)?;
        let mut more = super::link_tree::apply_tree_updates(&mut next, trees)?;
        next.take_linked_properties(linked);
        next.take_linked_policies(policies);
        next = next.with_linked_parameters(given, &mut more);
        next.prune_library_sources(&self.state);
        // The references to the linked bodies' faces stay on their faces
        // (mitcad#3087), and what the joints on those that are gone placed
        // stays where it is (mitcad#7945).
        more.extend(self.follow_linked_faces_holding(&mut next)?.messages);
        Ok(Some((next, more)))
    }
}
