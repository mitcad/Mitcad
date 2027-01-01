// SPDX-License-Identifier: MIT
//! Linked designs taken with what they link in turn (mitcad#8165,
//! mitcad#8206): a design that a linked design links changed, and the files
//! between were not saved with it.
//!
//! A linked design's file has the bodies its own links had when it was saved,
//! so reading it alone gives the holder nothing new. Update Link, Update All
//! Links and the opening of a design follow the saved links down instead
//! ([`LinkWalk`]): each linked design whose own links are behind takes them in
//! memory, the deepest first, as its Update All Links would
//! ([`Document::rebuilt_design`]), and the holder takes the design made so. No
//! file is written, no version is made and no other open design is touched.
//! Each file is read once, so that branches that share a design take the same
//! one, and each link is followed from the folder of the design that has it.
//!
//! The digest of a link is that of the file alone. What the holder took
//! beyond that file is recorded beside it ([`LinkedThrough`],
//! `DocState::linked_through`, the design file's `linked_through`): by the
//! links from the linked design's own on, the digest of the design each took.
//! While the files give the same again there is nothing to update. Whatever
//! else reads the file again (Choose Linked Parts, Show in Full, Locate
//! Missing File) takes it as it is saved, and the record goes: the link counts
//! as changed again while the designs below are ahead of the file.
//!
//! Which files those are is told by their digests alone, nothing evaluated
//! ([`Files::outlook`], [`Files::newer`]): for `Document::link_states`, and so
//! that designs whose links are not behind are not made here either.
//!
//! A link inside a linked design that cannot be followed or read, or that
//! leads back to the design that has it, leaves what that design's file has,
//! with a line that names the design; the others are taken all the same. A
//! component that had taken a change through such a link keeps its bodies: its
//! design's file does not have them.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::components::{file_label, followed_link};
use super::design_digest::digest_now;
use super::link_updates::{LinksUpdated, PlannedLinks, UnreadLinkFile};
use super::{DocState, Document, ModelError};
use crate::assembly::ExternalLink;
use crate::ids::{ComponentUid, FeatureUid};
use crate::kernel::Kernel;

/// The links below a linked design that it took otherwise than its file has
/// them: `C2`, or `C2/C1` for the link C1 of the design that C2 links, each
/// with the digest of the design it took.
pub(super) type ThroughLinks = BTreeMap<String, String>;

/// What a linked component took beyond its design's file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkedThrough {
    /// The link this is of, as it was then: its digest and base feature. A
    /// component linked otherwise since has another.
    digest: String,
    feature: FeatureUid,
    links: ThroughLinks,
}

impl DocState {
    /// What the link of `component` took beyond its design's file; empty when
    /// it has the file as it is saved.
    pub(super) fn link_through(&self, component: ComponentUid) -> Option<&ThroughLinks> {
        let link = self.assembly.component(component)?.link.as_ref()?;
        self.linked_through
            .get(&component)
            .filter(|t| t.digest == link.digest && t.feature == link.feature)
            .map(|t| &t.links)
    }

    /// Records what the link of `component`, as it is now, took beyond its
    /// design's file.
    pub(crate) fn set_link_through(&mut self, component: ComponentUid, links: ThroughLinks) {
        let link = self
            .assembly
            .component(component)
            .and_then(|c| c.link.as_ref())
            .filter(|_| !links.is_empty())
            .map(|link| (link.digest.clone(), link.feature));
        match link {
            Some((digest, feature)) => {
                let through = LinkedThrough {
                    digest,
                    feature,
                    links,
                };
                self.linked_through.insert(component, through);
            }
            None => {
                self.linked_through.remove(&component);
            }
        }
    }

    /// The records that hold, as the design file has them.
    pub(crate) fn links_through(&self) -> BTreeMap<ComponentUid, &BTreeMap<String, String>> {
        self.linked_through
            .keys()
            .filter_map(|c| Some((*c, self.link_through(*c)?)))
            .collect()
    }
}

/// What the links of `now` took that those of `saved`, the same design as its
/// file has it, did not.
pub(super) fn taken_beyond(saved: &DocState, now: &DocState) -> ThroughLinks {
    let mut found = ThroughLinks::new();
    for (component, link) in file_links(now) {
        let before = saved
            .assembly
            .component(component)
            .and_then(|c| c.link.as_ref())
            .map(|l| &l.digest);
        let through = now.link_through(component);
        if before == Some(&link.digest) && through == saved.link_through(component) {
            continue;
        }
        found.insert(component.to_string(), link.digest.clone());
        for (below, digest) in through.into_iter().flatten() {
            found.insert(format!("{component}/{below}"), digest.clone());
        }
    }
    found
}

/// The components a design links from files, with their links; library parts,
/// also those of a build library, are not among them.
fn file_links(design: &DocState) -> impl Iterator<Item = (ComponentUid, &ExternalLink)> {
    design
        .assembly
        .components
        .iter()
        .filter(|c| c.library.is_none())
        .filter(move |c| c.build.is_none() || design.options_part(c.uid).is_none())
        .filter_map(|c| Some((c.uid, c.link.as_ref()?)))
}

/// One file however its path is written.
fn identity(file: &Path) -> PathBuf {
    std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf())
}

/// Adds the lines that are not there yet.
fn add_new<T: Clone + PartialEq>(to: &mut Vec<T>, more: &[T]) {
    for line in more {
        if !to.contains(line) {
            to.push(line.clone());
        }
    }
}

/// The files one update, or one question about the links, read, each once.
#[derive(Default)]
pub(super) struct Files {
    texts: RefCell<HashMap<PathBuf, Arc<String>>>,
    /// The digests of designs, by the file and the digest a link recorded.
    digests: RefCell<HashMap<(PathBuf, String), String>>,
    /// The designs that link files; None: links none, or is no design.
    designs: RefCell<HashMap<PathBuf, Option<Rc<DocState>>>>,
    outlooks: RefCell<HashMap<PathBuf, Rc<Outlook>>>,
    rebuilt: RefCell<HashMap<PathBuf, Rc<Rebuilt>>>,
}

/// What the files say that a linked design takes beyond its own
/// ([`Files::outlook`]).
#[derive(Default)]
struct Outlook {
    through: ThroughLinks,
    /// The links in it or below that cannot be read, as [`Rebuilt::kept`].
    kept: BTreeSet<String>,
}

impl Files {
    fn text(&self, file: &Path) -> std::io::Result<Arc<String>> {
        let key = identity(file);
        if let Some(text) = self.texts.borrow().get(&key) {
            return Ok(Arc::clone(text));
        }
        let text = Arc::new(std::fs::read_to_string(file)?);
        self.texts.borrow_mut().insert(key, Arc::clone(&text));
        Ok(text)
    }

    fn design(&self, file: &Path) -> Option<Rc<DocState>> {
        let key = identity(file);
        if let Some(design) = self.designs.borrow().get(&key) {
            return design.clone();
        }
        let design = self
            .text(file)
            .ok()
            // A design without the field links nothing.
            .filter(|text| text.contains("\"link\""))
            .and_then(|text| crate::file::load_state_at(&text, file).ok())
            .map(|(design, _)| design)
            .filter(|design| file_links(design).next().is_some())
            .map(Rc::new);
        self.designs.borrow_mut().insert(key, design.clone());
        design
    }

    /// Whether the links from the design `from` on lead to `to`.
    fn lead_to(&self, from: &Path, to: &Path) -> bool {
        let to = identity(to);
        let mut seen = HashSet::new();
        let mut next = vec![from.to_path_buf()];
        while let Some(file) = next.pop() {
            let key = identity(&file);
            if key == to {
                return true;
            }
            if !seen.insert(key) {
                continue;
            }
            if let Some(design) = self.design(&file) {
                next.extend(
                    file_links(&design)
                        .filter(|(_, link)| link.board.is_none())
                        .filter_map(|(_, link)| followed_link(&link.path, file.parent()).ok()),
                );
            }
        }
        false
    }

    /// The digest the linked file `file` has now for `link`.
    fn digest(&self, file: &Path, link: &ExternalLink, text: &str) -> String {
        if let Some(options) = &link.board {
            return super::board_link::board_digest(text, file, options);
        }
        let key = (identity(file), link.digest.clone());
        if let Some(digest) = self.digests.borrow().get(&key) {
            return digest.clone();
        }
        let digest = digest_now(&link.digest, text);
        self.digests.borrow_mut().insert(key, digest.clone());
        digest
    }

    /// The file that `link` of the design `holder` leads to, and its digest
    /// now; None when it stays as saved: not followed, not readable, or
    /// leading back to `holder`.
    fn linked_now(&self, holder: &Path, link: &ExternalLink) -> Option<(PathBuf, String)> {
        let file = followed_link(&link.path, holder.parent()).ok()?;
        if link.board.is_none() && self.lead_to(&file, holder) {
            return None;
        }
        let text = self.text(&file).ok()?;
        let digest = self.digest(&file, link, &text);
        Some((file, digest))
    }

    /// What the design `file` would take beyond its file now, by the digests
    /// alone. It ends, as no link that leads back to its design is followed.
    fn outlook(&self, file: &Path) -> Rc<Outlook> {
        let key = identity(file);
        if let Some(done) = self.outlooks.borrow().get(&key) {
            return Rc::clone(done);
        }
        let mut found = Outlook::default();
        if let Some(design) = self.design(file) {
            let nothing = ThroughLinks::new();
            for (component, link) in file_links(&design) {
                let Some((target, digest)) = self.linked_now(file, link) else {
                    found.kept.insert(component.to_string());
                    continue;
                };
                let below: Rc<Outlook> = match link.board {
                    Some(_) => Rc::default(),
                    None => self.outlook(&target),
                };
                let kept = below.kept.iter().map(|k| format!("{component}/{k}"));
                found.kept.extend(kept);
                if digest == link.digest {
                    let saved = design.link_through(component).unwrap_or(&nothing);
                    if below.through == *saved {
                        continue;
                    }
                    if loses(saved, &below.through, &below.kept) {
                        found.kept.insert(component.to_string());
                        continue;
                    }
                }
                found.through.insert(component.to_string(), digest);
                for (link, digest) in &below.through {
                    let link = format!("{component}/{link}");
                    found.through.insert(link, digest.clone());
                }
            }
        }
        let found = Rc::new(found);
        self.outlooks.borrow_mut().insert(key, Rc::clone(&found));
        found
    }

    /// The link `key` (as [`ThroughLinks`] names it) below the design `file`:
    /// the file it leads to, the digest that the saved files give it and the
    /// one it has now.
    fn link_at(&self, file: &Path, key: &str) -> Option<(PathBuf, String, String)> {
        let mut holder = file.to_path_buf();
        let mut rest = key;
        // The outermost design that took the link otherwise says what it is.
        let mut saved: Option<String> = None;
        loop {
            let (component, below) = match rest.split_once('/') {
                Some((component, below)) => (component, Some(below)),
                None => (rest, None),
            };
            let component: ComponentUid = component.parse().ok()?;
            let design = self.design(&holder)?;
            let link = design.assembly.component(component)?.link.as_ref()?;
            let (target, now) = self.linked_now(&holder, link)?;
            let Some(below) = below else {
                let saved = saved.unwrap_or_else(|| link.digest.clone());
                return Some((target, saved, now));
            };
            if saved.is_none() {
                saved = design
                    .link_through(component)
                    .and_then(|through| through.get(below))
                    .cloned();
            }
            holder = target;
            rest = below;
        }
    }

    /// The files whose change a component lacks that is linked by `link` to
    /// `file` and took `through` beyond it: that file, and those the designs
    /// below link in turn. Empty when it has all that an update gives it; an
    /// error when `file` cannot be read.
    pub(super) fn newer(
        &self,
        file: &Path,
        link: &ExternalLink,
        through: Option<&ThroughLinks>,
    ) -> std::io::Result<Vec<PathBuf>> {
        let text = self.text(file)?;
        let mut newer = Vec::new();
        if self.digest(file, link, &text) != link.digest {
            newer.push(file.to_path_buf());
        }
        if link.board.is_some() {
            return Ok(newer);
        }
        let nothing = ThroughLinks::new();
        let through = through.unwrap_or(&nothing);
        let below = self.outlook(file);
        if below.through == *through
            || (newer.is_empty() && loses(through, &below.through, &below.kept))
        {
            return Ok(newer);
        }
        let links: BTreeSet<&String> = below.through.keys().chain(through.keys()).collect();
        for key in links {
            let Some((target, saved, now)) = self.link_at(file, key) else {
                continue;
            };
            if now != *through.get(key).unwrap_or(&saved) && !newer.contains(&target) {
                newer.push(target);
            }
        }
        if newer.is_empty() {
            newer.push(file.to_path_buf());
        }
        Ok(newer)
    }

    /// The files that the linked designs `files` link, at any depth, sorted;
    /// also those that are not there.
    pub(super) fn linked_below(&self, files: Vec<PathBuf>) -> Vec<PathBuf> {
        let mut seen = HashSet::new();
        let mut found = BTreeSet::new();
        let mut next = files;
        while let Some(file) = next.pop() {
            if !seen.insert(identity(&file)) {
                continue;
            }
            let Some(design) = self.design(&file) else {
                continue;
            };
            for (_, link) in file_links(&design) {
                if let Ok(target) = followed_link(&link.path, file.parent()) {
                    if link.board.is_none() {
                        next.push(target.clone());
                    }
                    found.insert(target);
                }
            }
        }
        found.into_iter().collect()
    }
}

/// Whether a component that took `through` has a change that its design, which
/// takes `now`, lacks because the link it came by is one of `kept`, not read.
fn loses(through: &ThroughLinks, now: &ThroughLinks, kept: &BTreeSet<String>) -> bool {
    through.iter().any(|(link, digest)| {
        now.get(link) != Some(digest)
            && kept.iter().any(|kept| {
                link.strip_prefix(kept.as_str())
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
            })
    })
}

/// A linked design with its own links updated.
#[derive(Default)]
pub(super) struct Rebuilt {
    /// The design, where it differs from its file.
    pub state: Option<DocState>,
    /// What it took that its file does not have; empty: it is as saved.
    pub through: ThroughLinks,
    /// The files updated in memory for it, the deepest first, its own last.
    files: Vec<String>,
    /// What updating them said.
    lines: Vec<String>,
    /// Why links in it or below stay as saved: said each time.
    standing: Vec<String>,
    unread: Vec<UnreadLinkFile>,
    /// Those links, as [`ThroughLinks`] names them.
    kept: BTreeSet<String>,
}

impl Rebuilt {
    /// Whether a component that took `through` has a change that this design
    /// lacks because the link it came by was not read.
    fn loses(&self, through: &ThroughLinks) -> bool {
        loses(through, &self.through, &self.kept)
    }
}

/// How a link is read, once what its design links in turn is known.
pub(super) enum LinkBelow {
    /// The file as it is saved, when that changed.
    File,
    /// The design although its file may be unchanged: this one, or None for
    /// the file as it is saved.
    Read(Option<Box<DocState>>),
    /// Not at all: it has all of it. The design it took, where at hand.
    Settled(Option<Rc<Rebuilt>>),
    /// Not at all, with the line that says why.
    Kept(String),
}

/// The links of one design followed down (see the module documentation): what
/// `Document::plan_links` is given for Update Link and Update All Links, and
/// what the opening of a design reads its links by.
#[derive(Default)]
pub(super) struct LinkWalk {
    files: Rc<Files>,
    /// The file of the design whose links these are; None: the open design.
    holder: Option<PathBuf>,
    /// The linked designs looked at.
    below: RefCell<BTreeMap<ComponentUid, Rc<Rebuilt>>>,
    /// The components that took their designs, those whose file is unchanged,
    /// and those that were not read.
    taken: RefCell<BTreeSet<ComponentUid>>,
    reread: RefCell<BTreeSet<ComponentUid>>,
    kept: RefCell<BTreeSet<ComponentUid>>,
    /// The lines that say why those were not read.
    standing: RefCell<Vec<String>>,
}

impl LinkWalk {
    /// The text of `file`, the same one for the whole of `walk`.
    pub(super) fn read(walk: Option<&Self>, file: &Path) -> std::io::Result<Arc<String>> {
        match walk {
            Some(walk) => walk.files.text(file),
            None => std::fs::read_to_string(file).map(Arc::new),
        }
    }

    /// The walk on from the links of the linked design `file`.
    fn inside(&self, file: &Path) -> Self {
        Self {
            files: Rc::clone(&self.files),
            holder: Some(file.to_path_buf()),
            ..Self::default()
        }
    }

    /// Whether the links are a linked design's, not the open one's.
    pub(super) fn nested(&self) -> bool {
        self.holder.is_some()
    }

    /// Whether the design `file` leads back to the one that links it here.
    fn goes_round(&self, file: &Path) -> bool {
        self.holder
            .as_deref()
            .is_some_and(|holder| self.files.lead_to(file, holder))
    }

    /// `component` stays as it is, `lines` say why.
    pub(super) fn keep(&self, component: ComponentUid, lines: &[String]) {
        self.kept.borrow_mut().insert(component);
        add_new(&mut self.standing.borrow_mut(), lines);
    }

    /// `component` takes its design.
    pub(super) fn take(&self, component: ComponentUid) {
        self.taken.borrow_mut().insert(component);
    }

    /// Whether `component` is read though its file is unchanged.
    pub(super) fn rereads(&self, component: ComponentUid) -> bool {
        self.reread.borrow().contains(&component)
    }

    /// Records in `state` what the components took beyond their files.
    pub(super) fn record(&self, state: &mut DocState) {
        let below = self.below.borrow();
        for component in &*self.taken.borrow() {
            let through = below.get(component).map(|r| r.through.clone());
            state.set_link_through(*component, through.unwrap_or_default());
        }
    }

    /// What the designs below have to say to the design that links them.
    fn found_below(&self) -> Rebuilt {
        let mut found = Rebuilt::default();
        let taken = self.taken.borrow();
        for (component, rebuilt) in &*self.below.borrow() {
            add_new(&mut found.standing, &rebuilt.standing);
            add_new(&mut found.unread, &rebuilt.unread);
            let kept = rebuilt.kept.iter().map(|k| format!("{component}/{k}"));
            found.kept.extend(kept);
            if taken.contains(component) && !rebuilt.through.is_empty() {
                add_new(&mut found.lines, &rebuilt.lines);
                add_new(&mut found.files, &rebuilt.files);
            }
        }
        let own = self.kept.borrow();
        found.kept.extend(own.iter().map(ToString::to_string));
        found
    }

    /// Adds to the open design's answer what the designs below have to say,
    /// and which files are behind what the design shows now.
    pub(super) fn tell(&self, done: &mut LinksUpdated) {
        let below = self.found_below();
        let own = std::mem::take(&mut done.messages);
        done.messages = below.standing;
        add_new(&mut done.messages, &below.lines);
        done.messages.extend(own);
        done.messages.extend(
            below
                .files
                .iter()
                .map(|file| format!("{file} takes the change when it is next opened or updated")),
        );
        done.unread_files.extend(below.unread);
    }
}

impl<K: Kernel> Document<K> {
    /// How the link of `component` to the design `file` is read. `same`: the
    /// file is the one it took. Without `walk` the files alone count.
    pub(super) fn link_below(
        &self,
        walk: Option<&LinkWalk>,
        component: ComponentUid,
        link: &ExternalLink,
        file: &Path,
        same: bool,
    ) -> Result<LinkBelow, ModelError> {
        let nothing = ThroughLinks::new();
        let through = self.state.link_through(component).unwrap_or(&nothing);
        let Some(walk) = walk else {
            // Its file has less than it took: nothing to read there.
            return Ok(if same && !through.is_empty() {
                LinkBelow::Settled(None)
            } else {
                LinkBelow::File
            });
        };
        if link.board.is_some() {
            return Ok(if same && walk.nested() {
                LinkBelow::Settled(None)
            } else {
                LinkBelow::File
            });
        }
        let below = self.rebuilt_design(walk, file)?;
        walk.below.borrow_mut().insert(component, Rc::clone(&below));
        if same && below.through == *through {
            // What a link saved before some record takes from its unchanged
            // file waits, in a linked design, until that is opened.
            return Ok(if walk.nested() || !through.is_empty() {
                LinkBelow::Settled(Some(below))
            } else {
                LinkBelow::File
            });
        }
        if same && below.loses(through) {
            return Ok(LinkBelow::Kept(format!(
                "{}: a design linked in {} could not be read, so it keeps the bodies saved with \
                 the project",
                self.state.assembly.name(component),
                file_label(&link.path)
            )));
        }
        if same {
            walk.reread.borrow_mut().insert(component);
        }
        Ok(LinkBelow::Read(below.state.clone().map(Box::new)))
    }

    /// The line for a link of a linked design that leads back to that design,
    /// which is not read; None for any other.
    pub(super) fn link_round_line(
        &self,
        walk: Option<&LinkWalk>,
        component: ComponentUid,
        link: &ExternalLink,
        file: &Path,
    ) -> Option<String> {
        let walk = walk.filter(|walk| link.board.is_none() && walk.goes_round(file))?;
        let holder = walk.holder.as_deref()?;
        Some(format!(
            "{}: {} links {} in turn, so neither is updated from the other; it keeps the bodies \
             saved with the project",
            self.state.assembly.name(component),
            file_label(&link.path),
            file_label(&holder.to_string_lossy())
        ))
    }

    /// The design `file` with every design it links updated from the saved
    /// files, in memory.
    fn rebuilt_design(&self, walk: &LinkWalk, file: &Path) -> Result<Rc<Rebuilt>, ModelError> {
        let key = identity(file);
        if let Some(done) = walk.files.rebuilt.borrow().get(&key) {
            return Ok(Rc::clone(done));
        }
        let rebuilt = match walk.files.design(file) {
            None => Rebuilt::default(),
            Some(saved) => match self.rebuild_design(walk, file, &saved) {
                Ok(rebuilt) => rebuilt,
                Err(ModelError::Cancelled) => return Err(ModelError::Cancelled),
                Err(e) => Rebuilt {
                    standing: vec![format!(
                        "in {}, the linked designs could not be updated ({e}); it is taken as it \
                         was saved",
                        file_label(&file.to_string_lossy())
                    )],
                    kept: file_links(&saved).map(|(c, _)| c.to_string()).collect(),
                    ..Rebuilt::default()
                },
            },
        };
        let rebuilt = Rc::new(rebuilt);
        walk.files
            .rebuilt
            .borrow_mut()
            .insert(key, Rc::clone(&rebuilt));
        Ok(rebuilt)
    }

    fn rebuild_design(
        &self,
        walk: &LinkWalk,
        file: &Path,
        saved: &DocState,
    ) -> Result<Rebuilt, ModelError> {
        // Nothing to take and nothing to say: the design is as its file has it.
        let outlook = walk.files.outlook(file);
        if outlook.through.is_empty() && outlook.kept.is_empty() {
            return Ok(Rebuilt::default());
        }
        let inner = walk.inside(file);
        let label = file_label(&file.to_string_lossy());
        // What the file keeps of its edges goes to the document's cache.
        let edges = (
            Arc::clone(&saved.found_edges),
            Arc::clone(&saved.edge_places),
        );
        let mut design = self.design_beside(saved.clone(), file)?;
        // Evaluated as it is saved first, as an open design is when its links
        // are updated; not when nothing is to change.
        if !outlook.through.is_empty() {
            design.evaluate_as_read()?;
        }
        let PlannedLinks { done, ready } =
            design.plan_links(&|_| true, file.parent(), Some(&inner))?;

        self.add_linked_work(design.take_linked_work());
        let mut rebuilt = inner.found_below();
        let told = |line: &String| format!("in {label}, {line}");
        let standing = inner.standing.take();
        let updated: BTreeSet<String> = done
            .updated
            .iter()
            .filter_map(|c| {
                let path = &design.state.assembly.component(*c)?.link.as_ref()?.path;
                let name = design.state.assembly.name(*c);
                Some(format!("{name} is updated from {path}"))
            })
            .collect();
        rebuilt.standing.extend(standing.iter().map(told));
        rebuilt.lines.extend(
            done.messages
                .iter()
                .filter(|line| !standing.contains(line) && !updated.contains(*line))
                .map(told),
        );
        rebuilt
            .unread
            .extend(done.unread_files.iter().map(|unread| UnreadLinkFile {
                message: told(&unread.message),
                path: unread.path.clone(),
            }));
        let Some((next, more)) = ready else {
            return Ok(rebuilt);
        };
        rebuilt.through = taken_beyond(saved, &next);
        if rebuilt.through.is_empty() {
            return Ok(rebuilt);
        }
        design.apply(|state| {
            *state = next;
            Ok(("Update All Links".to_owned(), ()))
        })?;
        rebuilt.lines.extend(more.iter().map(told));
        rebuilt.files.push(label);
        let mut state = std::mem::take(&mut design.state);
        (state.found_edges, state.edge_places) = edges;
        rebuilt.state = Some(state);
        Ok(rebuilt)
    }
}
