// SPDX-License-Identifier: MIT
//! Linked designs read again (mitcad#1416).
//!
//! `update_links` reads every linked design's file again when a design
//! opens, without an undo step. While the design is open, the `links`
//! query says which linked files changed since the design took their
//! bodies (the application's notice "<file> changed"), and `update_link`
//! reads them again at once: one component's file (Update Link) or every
//! linked design's (Update All Links), as one undo step. All of them read a
//! file only when it is in the design's project (mitcad#929), and a file
//! that cannot be read or taken leaves its component as it was, with a
//! message. An unchanged file whose purchased items its components do not
//! keep as it gives them (a link saved before mitcad#2941) gives them their
//! rows alone (mitcad#2950). A design linked as a skeleton gives its user
//! parameters with its geometry (mitcad#6566, `linked_parameters.rs`), also
//! from an unchanged file to a link that has not taken them yet. So do the
//! grain directions of a design's bodies (mitcad#7659, `linked_looks.rs`).
//! All of them also take what the linked designs link in turn, though the files
//! between were not saved with it (mitcad#8165, mitcad#8206,
//! `link_rebuilds.rs`).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::components::{followed_link, named_file};
use super::copy::CopySource;
use super::design_digest::digest_now;
use super::given_facts::{GivenFacts, StaleFacts};
use super::library_parts::LinkUpdate;
use super::link_rebuilds::{Files, LinkBelow, LinkWalk};
use super::link_tree::TreeUpdate;
use super::link_tree_options::FileOptions;
use super::linked_feature_names::LinkedFeatureNames;
use super::linked_looks;
use super::linked_masses::wants_masses;
use super::linked_policy::{LinkedPolicies, first_masses};
use super::{DocState, Document, ModelError, invalid};
use crate::assembly::{ExternalLink, LinkReferences};
use crate::features::{BaseBody, FeatureDef};
use crate::ids::ComponentUid;
use crate::kernel::Kernel;
use crate::notice::FeatureError;

/// A linked design as the `links` query reports it (mitcad#1416).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkState {
    pub component: ComponentUid,
    pub name: String,
    /// The link's path as the design saves it (relative to its folder).
    pub path: String,
    /// The file the link is followed to; None when it is not followed (a
    /// file outside the design's project, or no folder to follow it from).
    pub file: Option<PathBuf>,
    /// Linked with options (a derived part follows the design, mitcad#801).
    pub options: bool,
    /// An update has something to take: the file is not the text the
    /// component last took its bodies from, or a design that it links, at any
    /// depth, is not (mitcad#8206).
    pub changed: bool,
    /// The files that changed: the link's own, and those below it.
    pub changed_files: Vec<PathBuf>,
    /// The digest of the design the component last took.
    pub digest: String,
    /// Why the file is not followed or cannot be read.
    pub problem: Option<String>,
    /// The file is followed, but not there: renamed, moved or deleted
    /// outside MitCad (mitcad#7826).
    pub missing: bool,
}

/// What [`Document::update_link`] did: the components that took their
/// file again, and a line for each component read (taken, up to date, or
/// why not).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LinksUpdated {
    pub updated: Vec<ComponentUid>,
    pub messages: Vec<String>,
    /// The linked boards that took their file again without a copper or
    /// silkscreen layer that could not be built (mitcad#3161), as Insert
    /// Board reports them (mitcad#3009); the lines in `messages` say why.
    pub layers_left_out: Vec<BoardLayersLeftOut>,
    /// The items the update leaves broken (mitcad#3643): those that use a
    /// face of a linked body that is no longer there.
    pub broken: Vec<super::BrokenByLink>,
    /// Not made, because it would leave `broken` items and that was asked
    /// to be shown first (`update_link_checked`): nothing changed.
    pub held: bool,
    /// The linked files that were not read, each with its line in
    /// `messages` (mitcad#7827).
    pub unread_files: Vec<UnreadLinkFile>,
    /// What evaluating the linked designs read took, of an opening
    /// (`update_links_done`, mitcad#6131); nothing from the others.
    pub work: super::LinkedWork,
    /// The components of an opening (`update_links_done`) whose
    /// relationships lost a name the design's file has to the one their
    /// linked design gives (mitcad#7823): only a link saved before the
    /// names were recorded, never a rename that is followed or a name that
    /// is only recorded. The design's file is behind until it is saved.
    /// Nothing from the others, which are undo steps.
    pub names_replaced: Vec<ComponentUid>,
}

/// A linked file that was not read (mitcad#7827): gone, not readable, not a
/// design, or outside the design's project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreadLinkFile {
    /// Its line in [`LinksUpdated::messages`], word for word.
    pub message: String,
    /// The absolute path the link names.
    pub path: PathBuf,
}

impl UnreadLinkFile {
    /// The last line of `messages`, just said of the file `path`.
    pub(super) fn of_last(messages: &[String], path: &Path) -> Option<Self> {
        messages.last().map(|message| Self {
            message: message.clone(),
            path: path.to_path_buf(),
        })
    }
}

/// What Update Link would do (`Document::plan_link_update`, mitcad#3643):
/// its answer, and when anything is to change the undo step's label, the
/// state it makes and the lines applying it adds.
struct PlannedUpdate {
    done: LinksUpdated,
    ready: Option<(String, DocState, Vec<String>)>,
}

/// What reading some links again would do (`Document::plan_links`): the
/// answer without the lines of applying it, and, when anything is to
/// change, the state it makes and those lines.
pub(super) struct PlannedLinks {
    pub done: LinksUpdated,
    pub ready: Option<(DocState, Vec<String>)>,
}

/// A linked board read again with layers left out (mitcad#3161): the
/// board's component and the layers' keys (`copper_top`, `copper_bottom`,
/// `silkscreen_top`, `silkscreen_bottom`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardLayersLeftOut {
    pub component: ComponentUid,
    pub layers: Vec<String>,
}

impl<K: Kernel> Document<K> {
    /// The linked designs (library parts are read from their libraries and
    /// are not listed), in the order of the components, each with the file
    /// it is followed to and whether that file, or one that its design links
    /// in turn, changed. `base` is the
    /// design file's folder; left out, the folder the design was read from.
    pub fn link_states(&self, base: Option<&Path>) -> Vec<LinkState> {
        self.link_states_below(base).0
    }

    /// [`Document::link_states`], and the files that those designs link in
    /// turn, at any depth, also those that are not there (mitcad#8206). Each
    /// file is read once for both.
    pub fn link_states_below(&self, base: Option<&Path>) -> (Vec<LinkState>, Vec<PathBuf>) {
        let base = self.link_base(base);
        let files = Files::default();
        let states: Vec<LinkState> = self
            .state
            .assembly
            .components
            .iter()
            .filter(|c| c.library.is_none())
            .filter_map(|c| {
                let link = c.link.as_ref()?;
                let options = self.state.options_part(c.uid).is_some();
                if options && c.build.is_some() {
                    return None;
                }
                // With its components and options (mitcad#2695).
                let options = options
                    || link
                        .tree
                        .as_ref()
                        .is_some_and(|tree| tree.options.is_some());
                let (file, newer, problem) = match followed_link(&link.path, base.as_deref()) {
                    Err(why) => (None, Vec::new(), Some(why.problem())),
                    // A board's with its options and models (mitcad#2648), a
                    // design's with what it links in turn (mitcad#8206).
                    Ok(file) => match files.newer(&file, link, self.state.link_through(c.uid)) {
                        Ok(newer) => (Some(file), newer, None),
                        Err(e) => (
                            Some(file),
                            Vec::new(),
                            Some(format!("cannot read {} ({e})", link.path)),
                        ),
                    },
                };
                let missing = problem.is_some() && file.as_ref().is_some_and(|f| !f.is_file());
                Some(LinkState {
                    component: c.uid,
                    name: c.name.clone(),
                    path: link.path.clone(),
                    file,
                    options,
                    changed: !newer.is_empty(),
                    changed_files: newer,
                    digest: link.digest.clone(),
                    problem,
                    missing,
                })
            })
            .collect();
        let below = files.linked_below(states.iter().filter_map(|s| s.file.clone()).collect());
        (states, below)
    }

    /// How many components are linked to a file that is not followed from
    /// the design's folder (mitcad#6254: a copy in another project keeps
    /// their bodies as saved). Reads no linked file.
    pub fn links_not_followed(&self) -> usize {
        let base = self.source_directory();
        self.state
            .assembly
            .components
            .iter()
            .filter(|c| c.library.is_none())
            // As link_states: a part made from a build library's options.
            .filter(|c| c.build.is_none() || self.state.options_part(c.uid).is_none())
            .filter_map(|c| c.link.as_ref())
            .filter(|link| followed_link(&link.path, base.as_deref()).is_err())
            .count()
    }

    /// Reads the files of linked designs again now (mitcad#1416): that of
    /// `component` (Update Link), or every linked design's when it is None
    /// (Update All Links). The components whose file changed take its
    /// bodies (a design linked with options its design) as one undo step,
    /// `Update Link <name>` or `Update All Links`; when no file changed
    /// nothing changes and there is no undo step. A file that is not
    /// followed, cannot be read or cannot be taken leaves its component as
    /// it was, with a message. The linked designs are taken as they are with
    /// their own links updated, all the way down, from the saved files and
    /// without writing any (mitcad#8165, mitcad#8206, `link_rebuilds.rs`).
    /// `base` is the design file's folder; left
    /// out, the folder the design was read from.
    pub fn update_link(
        &mut self,
        component: Option<ComponentUid>,
        base: Option<&Path>,
    ) -> Result<LinksUpdated, ModelError> {
        self.update_link_checked(component, base, false)
    }

    /// [`Document::update_link`]; with `hold_if_breaking` (mitcad#3643,
    /// Update Link's preview) an update that would leave items broken (the
    /// features, model annotations and drawings' annotations that use a
    /// face of a linked body that is no longer there, found as the update
    /// itself finds them) is not made: the answer lists them in `broken`
    /// with `held` set, and the design and its undo history stay as they
    /// were. Either way `broken` lists what the update leaves broken.
    pub fn update_link_checked(
        &mut self,
        component: Option<ComponentUid>,
        base: Option<&Path>,
        hold_if_breaking: bool,
    ) -> Result<LinksUpdated, ModelError> {
        let PlannedUpdate { mut done, ready } = self.plan_link_update(component, base)?;
        let Some((label, next, more)) = ready else {
            return Ok(done);
        };
        // What it would leave broken, before anything changes
        // (mitcad#3643): the design and its undo history stay as they were.
        if hold_if_breaking && !done.broken.is_empty() {
            done.held = true;
            return Ok(done);
        }
        let more = self.apply(|state| {
            *state = next;
            Ok((label, more))
        })?;
        done.messages.extend(more);
        Ok(done)
    }

    /// Update Link's preview as a question (mitcad#3643, the
    /// `link_update_preview` query): what [`Document::update_link`] would
    /// do now, the same reads and the same following of the linked faces,
    /// nothing changed: the components it would update, its lines (with
    /// those of the faces it would mark as gone) and the items it would
    /// leave broken.
    pub fn link_update_preview(
        &self,
        component: Option<ComponentUid>,
        base: Option<&Path>,
    ) -> Result<LinksUpdated, ModelError> {
        let PlannedUpdate { mut done, ready } = self.plan_link_update(component, base)?;
        if let Some((_, _, more)) = ready {
            done.messages.extend(more);
        }
        Ok(done)
    }

    /// What Update Link would do (part of `update_link_checked` and
    /// `link_update_preview`): the answer without the lines of applying it,
    /// and, when anything is to change, the undo step's label, the state it
    /// makes and its lines.
    fn plan_link_update(
        &self,
        component: Option<ComponentUid>,
        base: Option<&Path>,
    ) -> Result<PlannedUpdate, ModelError> {
        if let Some(uid) = component {
            let a = &self.state.assembly;
            if !a.exists(uid) {
                return Err(invalid(format!("component {uid} does not exist")));
            }
            let linked = a
                .component(uid)
                .is_some_and(|c| c.link.is_some() && c.library.is_none());
            if !linked {
                return Err(invalid(format!(
                    "{} is not a linked design; only a design linked from a file is read again",
                    a.name(uid)
                )));
            }
        }
        let base = self.link_base(base);
        let only = |c: ComponentUid| component.is_none_or(|uid| uid == c);
        // The links are followed on from design to design (mitcad#8165).
        let walk = LinkWalk::default();
        let PlannedLinks { mut done, ready } =
            self.plan_links(&only, base.as_deref(), Some(&walk))?;
        walk.tell(&mut done);
        if ready.is_none() && done.messages.is_empty() {
            done.messages.push(match component {
                Some(uid) => {
                    let path = self
                        .state
                        .assembly
                        .component(uid)
                        .and_then(|c| c.link.as_ref())
                        .map(|l| l.path.clone())
                        .unwrap_or_default();
                    format!(
                        "{} is up to date with {path}",
                        self.state.assembly.name(uid)
                    )
                }
                None => "Every linked design is up to date".to_owned(),
            });
        }
        let label = match component {
            Some(uid) => format!("Update Link {}", self.state.assembly.name(uid)),
            None => "Update All Links".to_owned(),
        };
        Ok(PlannedUpdate {
            done,
            ready: ready.map(|(next, more)| (label, next, more)),
        })
    }

    /// The links of the components among `only` read again from `base`, for
    /// Update Link and Locate Missing File (`link_paths.rs`): nothing of
    /// the design changes. With `walk`, for Update Link, what the linked
    /// designs link in turn is taken with them (mitcad#8165); what that says
    /// is left to `walk`.
    pub(super) fn plan_links(
        &self,
        only: &dyn Fn(ComponentUid) -> bool,
        base: Option<&Path>,
        walk: Option<&LinkWalk>,
    ) -> Result<PlannedLinks, ModelError> {
        let mut messages = Vec::new();
        // The linked files not read (mitcad#7827).
        let mut unread_files = Vec::new();
        // The design policies linked components take (mitcad#6600).
        let mut policies = LinkedPolicies::new();
        let mut sources = self.options_file_updates(
            base,
            only,
            walk,
            &mut messages,
            &mut unread_files,
            &mut policies,
        )?;
        let mut trees = Vec::new();
        let mut facts = Vec::new();
        let mut layers_left_out = Vec::new();
        // The properties of linked designs that changed (mitcad#4504).
        let mut linked_properties = Vec::new();
        // The user parameters skeleton designs give (mitcad#6566).
        let mut linked_parameters = Vec::new();
        // The names of relationships linked before they recorded them
        // (mitcad#7367).
        let mut names = LinkedFeatureNames::new();
        let mut updates = self.file_link_updates(
            base,
            only,
            walk,
            &mut messages,
            &mut unread_files,
            &mut trees,
            &mut facts,
            &mut layers_left_out,
            &mut linked_properties,
            &mut policies,
            &mut linked_parameters,
            &mut names,
        )?;
        // An unchanged file read only so that its bodies record their
        // faces' names (mitcad#3643) is left to the design's next opening,
        // which has no undo step: Update Link changes what changed. One read
        // for its bodies' names (mitcad#3623) is made, and one that gives
        // them grain directions they did not take (mitcad#7659).
        let face_names_only = |link: &ExternalLink, digest: &str, grain: bool| {
            digest == link.digest
                && link.looks
                && !(grain && !link.grain)
                && !self.state.link_names_wanted(link)
        };
        // One read for what its design links has the digest it had. Nor is
        // one left out that takes its design's mass overrides (mitcad#8185),
        // which go by what its bodies record.
        let rereads = |c: ComponentUid| {
            let link = self
                .state
                .assembly
                .component(c)
                .and_then(|c| c.link.as_ref());
            walk.is_some_and(|walk| walk.rereads(c)) || first_masses(&policies, c, link)
        };
        updates.retain(|u| {
            rereads(u.0)
                || !(u.7.is_none() && face_names_only(&u.1, &u.2, linked_looks::gives_grain(&u.5)))
        });
        trees.retain(|t| {
            let link = self
                .state
                .assembly
                .component(t.component)
                .and_then(|c| c.link.as_ref());
            let grain = t.read.as_ref().is_some_and(|read| read.gives_grain());
            rereads(t.component) || !link.is_some_and(|l| face_names_only(l, &t.digest, grain))
        });
        // So is a design linked with options read again from an unchanged
        // file that gives none.
        sources.retain(|s| {
            let link = self
                .state
                .assembly
                .component(s.component)
                .and_then(|c| c.link.as_ref());
            s.source.is_some()
                || link.is_none_or(|l| !l.looks)
                || s.gives_grain()
                || first_masses(&policies, s.component, link)
        });
        let mut updated: Vec<ComponentUid> = sources
            .iter()
            .map(|s| s.component)
            .chain(updates.iter().map(|u| u.0))
            .chain(trees.iter().map(|t| t.component))
            .collect();
        // Those whose changed design gave other properties, its bodies kept
        // (mitcad#4504). One whose bodies stayed and whose properties are
        // the same took nothing (mitcad#6946): no undo step.
        for c in self.state.properties_changing(&linked_properties) {
            if !updated.contains(&c) {
                updated.push(c);
            }
        }
        // Those that take their design's user parameters (mitcad#6566).
        for (c, _) in &linked_parameters {
            if !updated.contains(c) {
                updated.push(*c);
            }
        }
        // Those that took the purchased items of their unchanged file
        // (mitcad#2950).
        for (c, _) in &facts {
            let linked = self
                .state
                .assembly
                .component(*c)
                .is_some_and(|d| d.link.is_some());
            if linked && !updated.contains(c) {
                updated.push(*c);
            }
        }
        // Those that took the design policy of their unchanged file
        // (mitcad#6600).
        for c in self.state.policies_changing(&policies) {
            if !updated.contains(&c) {
                updated.push(c);
            }
        }
        // Those whose relationships took their names from their unchanged
        // file (mitcad#7367); only recording them is left to the opening.
        for c in self.state.feature_names_changing(&names) {
            if !updated.contains(&c) {
                updated.push(c);
            }
        }
        if updated.is_empty() && facts.is_empty() {
            return Ok(PlannedLinks {
                done: LinksUpdated {
                    updated,
                    messages,
                    layers_left_out,
                    unread_files,
                    ..LinksUpdated::default()
                },
                ready: None,
            });
        }
        let before = self.state.clone();
        let mut next = self.state_to_edit();
        next.take_facts(facts);
        next.take_linked_feature_names(names);
        let known = linked_looks::part_sources(&self.result);
        super::component_options::apply_file_updates(&mut next, sources, &known)?;
        apply_link_updates(&mut next, updates)?;
        // Those kept with their components (mitcad#2209).
        let mut more = super::link_tree::apply_tree_updates(&mut next, trees)?;
        // What they took beyond their files (mitcad#8165).
        if let Some(walk) = walk {
            walk.record(&mut next);
        }
        // Their designs' properties now (mitcad#4504).
        next.take_linked_properties(linked_properties);
        // And their design policies.
        next.take_linked_policies(policies);
        // And their user parameters, in the same step (mitcad#6566).
        next = next.with_linked_parameters(linked_parameters, &mut more);
        // A file read again leaves its old source unused (mitcad#801).
        next.prune_library_sources(&before);
        // The references to the linked bodies' faces stay on their faces
        // (mitcad#3087), by their names first (mitcad#3643).
        let followed = self.follow_linked_faces_reported(&before, &mut next)?;
        // What the joints it leaves broken placed stays where it is
        // (mitcad#7945).
        self.hold_left(&mut next, &followed.left);
        more.extend(followed.messages);
        Ok(PlannedLinks {
            done: LinksUpdated {
                updated,
                messages,
                layers_left_out,
                broken: followed.broken,
                unread_files,
                ..LinksUpdated::default()
            },
            ready: Some((next, more)),
        })
    }

    /// The bodies of a linked component's base feature now, each with its
    /// number and first face (mitcad#2130).
    fn linked_bodies(&self, link: &ExternalLink) -> Vec<crate::features::BaseBody> {
        match self.state.entry(link.feature).map(|e| &e.def) {
            Some(FeatureDef::Base(base)) => self.numbered_bodies(link.feature, &base.bodies),
            _ => Vec::new(),
        }
    }

    /// The folder relative links are followed from: `base`, else the folder
    /// the design was read from.
    pub(super) fn link_base(&self, base: Option<&Path>) -> Option<PathBuf> {
        base.map(Path::to_path_buf)
            .or_else(|| self.source_directory())
    }

    /// The linked designs (not library parts, not designs linked with
    /// options) among `only` whose files changed, read again (part of
    /// `update_links` and `update_link`): each component's new bodies and
    /// mount frames with the file's digest, and a line per file that
    /// changed or could not be read or taken. Only a file in the design's
    /// project is read (mitcad#929). A link made before mitcad#1921
    /// (`ExternalLink::looks` false) is read once even when its file is
    /// unchanged, so that its bodies take their materials (mitcad#1923);
    /// so is one whose bodies show generated names where the design names
    /// them (mitcad#3623, `linked_names.rs`), and one whose bodies did not
    /// take the grain directions the design gives them (mitcad#7659). A design linked with its components (mitcad#2209) is read with
    /// them, into `trees`. The purchased items an unchanged file gives
    /// components that do not keep them yet go into `facts` (mitcad#2950).
    /// A linked board taken without a copper or silkscreen layer that could
    /// not be built goes into `layers_left_out` with those layers, its
    /// lines saying why (mitcad#3161). The stored properties a changed
    /// design gives the component linking it go into `linked`
    /// (mitcad#4504), its design policy into `policies` (mitcad#6600: also
    /// an unchanged design's, for a link that did not take it yet), and the
    /// user parameters a design gives a component that takes its sketches
    /// and construction geometry into `parameters` (mitcad#6566). The names
    /// an unchanged design gives the relationships of a link that did not
    /// record them go into `names` (mitcad#7367). A file that was not read
    /// goes into `unread_files` with its line (mitcad#7827). With `walk` the
    /// linked designs are taken with what they link in turn updated
    /// (mitcad#8165, `link_rebuilds.rs`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn file_link_updates(
        &self,
        base: Option<&Path>,
        only: &dyn Fn(ComponentUid) -> bool,
        walk: Option<&LinkWalk>,
        messages: &mut Vec<String>,
        unread_files: &mut Vec<UnreadLinkFile>,
        trees: &mut Vec<TreeUpdate>,
        facts: &mut Vec<StaleFacts>,
        layers_left_out: &mut Vec<BoardLayersLeftOut>,
        linked: &mut super::linked_properties::LinkedProperties,
        policies: &mut LinkedPolicies,
        parameters: &mut super::linked_parameters::LinkedParameters,
        names: &mut LinkedFeatureNames,
    ) -> Result<Vec<LinkUpdate>, ModelError> {
        let links: Vec<(ComponentUid, ExternalLink)> = self
            .state
            .assembly
            .components
            .iter()
            .filter(|c| only(c.uid))
            // Library parts are read from their libraries (mitcad#64).
            .filter(|c| c.library.is_none())
            // A design linked with options is a source (mitcad#801).
            .filter(|c| self.state.options_part(c.uid).is_none())
            .filter_map(|c| Some((c.uid, c.link.clone()?)))
            .collect();
        let mut updates = Vec::new();
        for (component, link) in links {
            let name = self.state.assembly.name(component);
            let before = messages.len();
            let keep = |messages: &[String]| {
                if let Some(walk) = walk {
                    walk.keep(component, &messages[before..]);
                }
            };
            let resolved = match followed_link(&link.path, base) {
                Ok(resolved) => resolved,
                Err(why) => {
                    messages.push(why.kept_bodies(&name));
                    if let Some(file) = named_file(&link.path, base) {
                        unread_files.extend(UnreadLinkFile::of_last(messages, &file));
                    }
                    messages.extend(self.state.kept_parameters_line(component));
                    keep(messages);
                    continue;
                }
            };
            if let Some(line) = self.link_round_line(walk, component, &link, &resolved) {
                messages.push(line);
                keep(messages);
                continue;
            }
            let text = match LinkWalk::read(walk, &resolved) {
                Ok(text) => text,
                // A design linked with its bodies, sketches and
                // construction geometry keeps them all, said in words
                // (mitcad#3800, mitcad#3874).
                Err(_) if link.references.is_some() && self.state.link_holds_bodies(&link) => {
                    messages.push(format!(
                        "{name}: its file cannot be read, so its linked bodies, sketches and \
                         construction geometry could not be read; it keeps those saved with the \
                         project"
                    ));
                    unread_files.extend(UnreadLinkFile::of_last(messages, &resolved));
                    messages.extend(self.state.kept_parameters_line(component));
                    keep(messages);
                    continue;
                }
                // A design without bodies keeps its sketches and
                // construction geometry (mitcad#3537).
                Err(e) if link.references.is_some() => {
                    messages.push(format!(
                        "{name}: cannot read {} ({e}); it keeps the sketches and construction \
                         geometry saved with the project",
                        link.path
                    ));
                    unread_files.extend(UnreadLinkFile::of_last(messages, &resolved));
                    messages.extend(self.state.kept_parameters_line(component));
                    keep(messages);
                    continue;
                }
                Err(e) => {
                    messages.push(format!(
                        "{name}: cannot read {} ({e}); it keeps the bodies saved with the project",
                        link.path
                    ));
                    unread_files.extend(UnreadLinkFile::of_last(messages, &resolved));
                    keep(messages);
                    continue;
                }
            };
            // A board's digest takes its options and its models' files
            // too (mitcad#2648).
            let new_digest = match &link.board {
                Some(options) => super::board_link::board_digest(&text, &resolved, options),
                None => digest_now(&link.digest, &text),
            };
            // Unchanged: read only for the materials of a link made before
            // them (mitcad#1923); a link shown by its envelope has none.
            // Also for the names of the bodies of a link saved before they
            // took them (mitcad#3623).
            let mut once = new_digest == link.digest;
            // What it links in turn (mitcad#8165).
            let mut rebuilt = None;
            match self.link_below(walk, component, &link, &resolved, once)? {
                LinkBelow::File => {}
                LinkBelow::Read(design) => {
                    once = false;
                    rebuilt = design;
                }
                LinkBelow::Settled(design) => {
                    if walk.is_some_and(LinkWalk::nested) {
                        continue;
                    }
                    messages.extend(self.state.gone_reference_lines(component, &link));
                    // A parameter refused before may be taken now
                    // (mitcad#6566).
                    let given = design
                        .as_ref()
                        .and_then(|design| design.state.as_ref())
                        .filter(|_| self.state.wants_parameters(component))
                        .map(|design| super::linked_parameters::design_parameters(design, &text))
                        .filter(|given| !given.is_empty());
                    match given {
                        Some(given) => parameters.push((component, given)),
                        None => messages.extend(self.state.gone_parameter_lines(component)),
                    }
                    continue;
                }
                LinkBelow::Kept(line) => {
                    messages.push(line);
                    keep(messages);
                    continue;
                }
            }
            let body_names =
                once && link.looks && link.board.is_none() && self.state.link_names_wanted(&link);
            // For the grain directions of a link saved before its bodies took
            // them (mitcad#7659).
            let grain = once && linked_looks::wants_grain(&link, &text);
            // For the mass overrides of a design linked before its link kept
            // them (mitcad#8185).
            let masses = once && wants_masses(&link, &text);
            // And for the names of its relationships (mitcad#7367) and which
            // of its components are from libraries (mitcad#7679) or linked
            // from files (mitcad#8096).
            let feature_names = once
                && (self.state.feature_names_wanted(&link)
                    || self.state.library_parts_wanted(&link)
                    || self.state.nested_links_wanted(&link));
            let file = super::components::file_label(&link.path);
            // A link whose bodies record no names of their faces yet
            // (mitcad#3643) is read once too: the unchanged file is the
            // revision its bodies were read from, so the names it gives are
            // theirs.
            // A plain link of a design that shows sketches or construction
            // geometry, made before mitcad#3800 linked them (mitcad#3920,
            // GitHub #1313), is read once too: it takes them as a fresh
            // insert does. The design read for that is the one taken.
            let up_to_date = once
                && (link.looks || link.envelope.is_some())
                && !body_names
                && !grain
                && !(masses && link.envelope.is_none())
                && !self.link_lacks_face_names(&link);
            let mut switching = if up_to_date {
                unchanged_switch(&link, &text, &resolved)
            } else {
                None
            };
            if up_to_date && switching.is_none() {
                // A link saved before it took its design's policy
                // (mitcad#6600) takes it, without its bodies read again; so
                // the names of its relationships (mitcad#7367).
                let policy = !link.policy && link.board.is_none();
                if (policy || masses || feature_names)
                    && let Ok((design, _)) = crate::file::load_state_at(&text, &resolved)
                {
                    if let Some(taken) = self.policy_to_take(&design, component, &link, false)? {
                        messages.extend(self.state.taken_policy_line(&taken, &link.path));
                        policies.push(taken);
                    }
                    if feature_names {
                        self.state.unrecorded_feature_names(
                            component, &link, &design, &file, names, messages,
                        );
                    }
                }
                // A link saved before its components kept the design's
                // purchased items (mitcad#2941) takes them, without its
                // bodies read again (mitcad#2950). A file without any keeps
                // none and is not read.
                let wanted = link.board.is_none()
                    && (text.contains("\"purchased")
                        || text.contains("\"flow\"")
                        || self.state.link_keeps_facts(component, &link));
                if wanted {
                    facts.extend(
                        self.unchanged_link_facts(component, &link, &text, &resolved, messages),
                    );
                }
                // What a design without bodies no longer has, said again
                // until it is repaired (mitcad#3537).
                messages.extend(self.state.gone_reference_lines(component, &link));
                // Its user parameters, for a link that has not taken them
                // (mitcad#6566); else those it no longer has, said again.
                if self.state.wants_parameters(component)
                    && let Some(given) = unchanged_parameters(&text, &resolved)
                {
                    parameters.push((component, given));
                } else {
                    messages.extend(self.state.gone_parameter_lines(component));
                }
                continue;
            }
            // The board's layers that could not be built (mitcad#3161).
            let mut left_out = Vec::new();
            let source = match &link.board {
                // A board's design built from its file, with a line for
                // each footprint that did not come in as the file has it
                // and for each layer left out (mitcad#3009).
                Some(options) => self
                    .board_from_text(&text, &resolved, options)
                    .map(|design| {
                        messages.extend(design.messages.iter().map(|m| format!("{name}: {m}")));
                        left_out = design
                            .layers_left_out
                            .iter()
                            .map(|k| (*k).to_owned())
                            .collect();
                        design.state
                    }),
                None => match rebuilt
                    .take()
                    .map(|design| *design)
                    .or_else(|| switching.take())
                {
                    Some(source) => Ok(source),
                    None => crate::file::load_state_at(&text, &resolved)
                        .map(|(source, _)| source)
                        .map_err(|e| invalid(e.to_string())),
                },
            };
            // A design that changed gives its properties again
            // (mitcad#4504): its root's, or its one component's, as an
            // insert takes them.
            if !once
                && link.board.is_none()
                && link.parts.is_none()
                && let Ok(design) = &source
            {
                let top = super::link_tree::single_component(design)
                    .map_or(ComponentUid::ROOT, |top| top.component);
                linked.push((
                    component,
                    super::linked_properties::design_properties(design, top),
                ));
            }
            // And its design policy (mitcad#6600): a changed design's once
            // it is taken, below; that of an unchanged one now, for a link
            // that did not take it yet.
            let mut policy = match &source {
                Ok(design) => self.policy_to_take(design, component, &link, !once)?,
                Err(_) => None,
            };
            if once && let Some(taken) = policy.take() {
                messages.extend(self.state.taken_policy_line(&taken, &link.path));
                policies.push(taken);
            }
            // The names of its relationships from the unchanged design
            // (mitcad#7367); a changed one's come with their definitions.
            if feature_names && let Ok(design) = &source {
                self.state
                    .unrecorded_feature_names(component, &link, design, &file, names, messages);
            }
            // Its user parameters, when it is taken as a skeleton
            // (mitcad#6566): of an unchanged file only while the link has
            // not taken them.
            let given = match &source {
                Ok(design)
                    if link.board.is_none()
                        && link.parts.is_none()
                        && (!once
                            || link.references.is_none()
                            || self.state.wants_parameters(component)) =>
                {
                    Some(super::linked_parameters::design_parameters(design, &text))
                }
                _ => None,
            };
            let not_a_design = source.is_err();
            let read = LinkRead {
                component,
                source,
                resolved: &resolved,
                digest: new_digest,
                once,
            };
            let taken = (trees.len(), updates.len());
            let said = messages.len();
            self.read_linked_design(link, read, messages, trees, &mut updates)?;
            if not_a_design && messages.len() > said {
                unread_files.extend(UnreadLinkFile::of_last(messages, &resolved));
            }
            // With its sketches and construction geometry (an update with
            // references), never without them.
            let skeleton = updates.len() > taken.1 && updates.last().is_some_and(|u| u.7.is_some());
            match given {
                Some(given) if skeleton => parameters.push((component, given)),
                _ if taken == (trees.len(), updates.len()) => {
                    messages.extend(self.state.kept_parameters_line(component));
                    keep(messages);
                }
                _ => {}
            }
            // A design that could not be taken leaves the policy too.
            if taken != (trees.len(), updates.len()) {
                policies.extend(policy);
                if let Some(walk) = walk {
                    walk.take(component);
                }
            }
            // Reported only for a board that took its file: one that could
            // not be taken keeps its bodies, layers and all.
            if !left_out.is_empty() && taken != (trees.len(), updates.len()) {
                layers_left_out.push(BoardLayersLeftOut {
                    component,
                    layers: left_out,
                });
            }
        }
        Ok(updates)
    }

    /// The purchased items and the flow data (mitcad#7193) an unchanged
    /// linked file gives its components where they keep others (mitcad#2950: a link saved before mitcad#2941
    /// keeps none), with a line saying so; nothing when the file cannot be
    /// read. A design linked with its components and options is read in
    /// its options from the source the design keeps of it.
    fn unchanged_link_facts(
        &self,
        component: ComponentUid,
        link: &ExternalLink,
        text: &str,
        resolved: &Path,
        messages: &mut Vec<String>,
    ) -> Vec<StaleFacts> {
        let options = link.tree.as_ref().is_some_and(|t| t.options.is_some());
        let source = if options {
            match self
                .state
                .component_options(component)
                .and_then(|o| o.configured)
            {
                Some(configured) => configured.state,
                None => return Vec::new(),
            }
        } else {
            match crate::file::load_state_at(text, resolved) {
                Ok((source, _)) => source,
                Err(_) => return Vec::new(),
            }
        };
        let stale = self.state.stale_facts(component, link, &source);
        messages.extend(self.state.facts_taken(component, &stale, &link.path));
        stale
    }

    /// A linked design read (part of `file_link_updates`), or the design
    /// edited in place taken by its holder (mitcad#2321,
    /// `edit_in_place.rs`): the component's new bodies and mount frames
    /// into `updates`, or, linked with its components, into `trees`, with a
    /// line about it; a design that cannot be taken leaves the component as
    /// it was, with a line saying why. What failed in the design on being
    /// read, in the chosen parts of a link that has them (mitcad#7200), is
    /// named with the reason in a line of its own (mitcad#6946) and kept
    /// with the link that takes the design (mitcad#7658).
    pub(super) fn read_linked_design(
        &self,
        link: ExternalLink,
        read: LinkRead<'_>,
        messages: &mut Vec<String>,
        trees: &mut Vec<TreeUpdate>,
        updates: &mut Vec<LinkUpdate>,
    ) -> Result<(), ModelError> {
        // A board's bodies are the board's.
        let design = link.board.is_none();
        let parts = link.parts.clone();
        let (component, once) = (read.component, read.once);
        let before = (trees.len(), updates.len());
        // What another reading (an insert's) left there.
        let _ = self.take_failed_features();
        self.read_design_of_link(link, read, messages, trees, updates)?;
        let failures = self
            .take_link_failures(parts.as_deref())
            .unwrap_or_default();
        // An unchanged file that gives the holder nothing changes nothing.
        if design && (!once || before != (trees.len(), updates.len())) {
            messages.extend(self.state.failure_lines(component, &failures));
            if let Some(update) = updates.get_mut(before.1) {
                update.1.failures.clone_from(&failures);
            }
            if let Some(update) = trees.get_mut(before.0) {
                update.failures = failures;
            }
        }
        Ok(())
    }

    /// Why a linked design read again with its sketches gives its link
    /// nothing: it made no body, as it could not build those it shows,
    /// while the link holds some. They stay (mitcad#6946), as a plain
    /// link's do. None for a design that shows no body any more: it comes
    /// in with its sketches alone (mitcad#3874).
    fn lost_every_body(&self, link: &ExternalLink, bodies: &[BaseBody]) -> Option<String> {
        (bodies.is_empty() && self.state.link_holds_bodies(link) && self.has_unbuilt_bodies())
            .then(|| format!("{} has no bodies to show", link.path))
    }

    /// [`Document::read_linked_design`] but for what failed in the design.
    fn read_design_of_link(
        &self,
        mut link: ExternalLink,
        read: LinkRead<'_>,
        messages: &mut Vec<String>,
        trees: &mut Vec<TreeUpdate>,
        updates: &mut Vec<LinkUpdate>,
    ) -> Result<(), ModelError> {
        let LinkRead {
            component,
            source,
            resolved,
            digest: new_digest,
            once,
        } = read;
        let name = self.state.assembly.name(component);
        // A plain link whose design now shows sketches or construction
        // geometry (mitcad#3874): read whole with them, as a fresh insert
        // links the design, its bodies keeping their ids, names and what
        // was set on them here (`apply_link_updates`).
        if let Ok(design) = &source {
            let origin = CopySource::Document(resolved.parent());
            match self.plain_link_mixed_read(&link, design, &origin) {
                Ok(None) => {}
                Ok(Some(mixed)) => {
                    if let Some(e) = self.lost_every_body(&link, &mixed.bodies) {
                        messages.push(format!(
                            "{name}: {e}; it keeps the bodies saved with the project"
                        ));
                        return Ok(());
                    }
                    messages.push(format!("{name} is updated from {}", link.path));
                    let mut read = mixed.read;
                    let mounts = std::mem::take(&mut read.mounts);
                    // None of them linked yet: every one comes in after
                    // the base feature.
                    let none = LinkReferences {
                        top: read.top,
                        items: Vec::new(),
                        parameters: false,
                    };
                    let (update, lines) = self
                        .state
                        .plan_reference_update(component, &none, read, &link.path);
                    messages.extend(lines);
                    let given = design.whole_facts();
                    updates.push((
                        component,
                        link,
                        new_digest,
                        mixed.bodies,
                        mounts,
                        mixed.looks,
                        given,
                        Some(update),
                    ));
                    return Ok(());
                }
                Err(ModelError::Cancelled) => return Err(ModelError::Cancelled),
                Err(e) => {
                    messages.push(format!(
                        "{name}: {e}; it keeps the bodies saved with the project"
                    ));
                    return Ok(());
                }
            }
        }
        // With its components (mitcad#2209): read with them.
        if let Some(tree) = &link.tree {
            // In its options (mitcad#2695): the file's design kept as its
            // source and configured; a bound value its rules no longer
            // allow keeps what was made, with the options' error.
            let mut refresh = None;
            let source = match (source, &tree.options) {
                (Ok(source), Some(options)) => {
                    match self.tree_file_options(&link.path, &source, options) {
                        Ok(FileOptions::Read(configured, read)) => {
                            refresh = Some(read);
                            Ok(*configured)
                        }
                        Ok(FileOptions::Kept(read, why)) => {
                            messages.push(format!(
                                "{name}: {why}; it keeps what it was read as until its values \
                                 are allowed"
                            ));
                            trees.push(TreeUpdate {
                                component,
                                digest: new_digest,
                                file: super::components::file_label(&link.path),
                                read: None,
                                envelopes: Vec::new(),
                                options: Some(read),
                                failures: Vec::new(),
                            });
                            return Ok(());
                        }
                        Err(e) => Err(e),
                    }
                }
                (source, _) => source,
            };
            let read = match source {
                Ok(source) => {
                    // Linked as its one component (mitcad#2429): so again
                    // while the design keeps that shape, else with its root.
                    let top = super::link_tree::top_now(tree, &source);
                    self.design_tree(
                        &source,
                        &link.path,
                        &CopySource::Document(resolved.parent()),
                        link.parts.as_deref(),
                        Some((component, tree)),
                        top.as_ref(),
                    )
                    .and_then(|read| {
                        let envelopes = self.read_tree_envelopes(
                            &source,
                            &link.path,
                            read.parts.as_deref(),
                            tree,
                            read.top.as_ref(),
                        )?;
                        Ok((read, envelopes))
                    })
                }
                Err(e) => Err(e),
            };
            match read {
                Ok((read, envelopes)) => {
                    // An unchanged file read for its bodies' names
                    // (mitcad#3623); read only to record its faces' names
                    // (mitcad#3643), nothing to say.
                    if once && link.looks && self.state.link_names_wanted(&link) {
                        messages.push(format!("{name} takes the body names of {}", link.path));
                    } else if !(once && link.looks) {
                        messages.push(format!("{name} is updated from {}", link.path));
                    } else if !link.grain && read.gives_grain() {
                        // Or for their grain directions (mitcad#7659).
                        messages.push(linked_looks::grain_line(&name, &link.path));
                    }
                    trees.push(TreeUpdate {
                        component,
                        digest: new_digest,
                        file: super::components::file_label(&link.path),
                        read: Some(read),
                        envelopes,
                        options: refresh,
                        failures: Vec::new(),
                    });
                }
                Err(ModelError::Cancelled) => return Err(ModelError::Cancelled),
                Err(e) => messages.push(format!(
                    "{name}: {e}; it keeps the bodies saved with the project"
                )),
            }
            return Ok(());
        }
        // A design without bodies linked for its sketches and
        // construction geometry (mitcad#3537): read with them.
        if let Some(references) = link.references.clone() {
            let origin = CopySource::Document(resolved.parent());
            // Said in words, the reason (which may name the file) left to
            // the agents' detail (mitcad#3920).
            let not_a_design = source.is_err();
            let read = source
                .and_then(|source| self.reference_reread(&source, &link, &references, &origin));
            match read {
                Ok(mut read) => {
                    if let Some(e) = self.lost_every_body(&link, &read.bodies) {
                        messages.push(format!(
                            "{name}: {e}; it keeps the bodies saved with the project"
                        ));
                        return Ok(());
                    }
                    if !once {
                        messages.push(format!("{name} is updated from {}", link.path));
                    } else if link.looks {
                        // Read for its bodies' grain directions (mitcad#7659).
                        messages.extend(linked_looks::taken_line(
                            &name,
                            &link,
                            &read.looks,
                            &link.path,
                        ));
                    }
                    let mounts = std::mem::take(&mut read.read.mounts);
                    let (update, lines) = self.state.plan_reference_update(
                        component,
                        &references,
                        read.read,
                        &link.path,
                    );
                    messages.extend(lines);
                    updates.push((
                        component,
                        link,
                        new_digest,
                        read.bodies,
                        mounts,
                        read.looks,
                        read.given,
                        Some(update),
                    ));
                }
                Err(ModelError::Cancelled) => return Err(ModelError::Cancelled),
                // With its bodies too (mitcad#3874).
                Err(e) if self.state.link_holds_bodies(&link) => {
                    let words = if not_a_design {
                        format!(
                            "{name}: its file is not a design that can be read, so its linked \
                             bodies, sketches and construction geometry could not be read; it \
                             keeps those saved with the project"
                        )
                    } else {
                        format!(
                            "{name}: its design could not be built, so its linked bodies, \
                             sketches and construction geometry could not be read; it keeps \
                             those saved with the project"
                        )
                    };
                    messages.push(
                        FeatureError::new(words)
                            .with_detail(format!(
                                "{name}: its linked bodies, sketches and construction geometry \
                                 could not be read ({e}); it keeps those saved with the project"
                            ))
                            .text(),
                    );
                }
                // The file is not a design (mitcad#3920): in words.
                Err(e) if not_a_design => messages.push(
                    FeatureError::new(format!(
                        "{name}: its file is not a design that can be read; it keeps the \
                         sketches and construction geometry saved with the project"
                    ))
                    .with_detail(format!(
                        "{name}: {e}; it keeps the sketches and construction geometry saved \
                         with the project"
                    ))
                    .text(),
                ),
                Err(e) => messages.push(format!(
                    "{name}: {e}; it keeps the sketches and construction geometry saved with \
                     the project"
                )),
            }
            return Ok(());
        }
        // The lines about chosen parts gone from the design
        // (mitcad#2130).
        let mut gone = Vec::new();
        // The design's purchased items, all of them (mitcad#2941), and its
        // flow data (mitcad#7193); chosen parts have none.
        let given = match (&source, &link.parts) {
            (Ok(source), None) => source.whole_facts(),
            _ => GivenFacts::default(),
        };
        let parts = match source {
            // A link shown by its envelope takes the file's envelope
            // again (mitcad#1271), of the chosen parts when it has them
            // (mitcad#2130).
            Ok(source) => match (link.envelope, link.parts.clone()) {
                (Some(detail), parts) => self
                    .design_envelope_chosen(&source, &link.path, Some(detail), parts.as_deref())
                    .map(|(bodies, mounts, _)| (bodies, mounts, Vec::new())),
                // Only the chosen parts (mitcad#2130); a part gone keeps
                // its saved bodies.
                (None, Some(parts)) => {
                    let before = self.linked_bodies(&link);
                    self.chosen_parts(
                        &source,
                        &link.path,
                        &CopySource::Document(resolved.parent()),
                        &parts,
                        Some((before.as_slice(), false)),
                    )
                    .map(|read| {
                        gone = read.messages;
                        link.parts = Some(read.parts);
                        (read.bodies, read.mounts, read.looks)
                    })
                }
                // A link that holds no bodies yet (New Component in Its Own
                // File, mitcad#6002) has none to keep: it takes a design
                // that still shows none too (mitcad#6191).
                (None, None) if !self.state.link_holds_bodies(&link) => self.design_parts_if_any(
                    &source,
                    &link.path,
                    &CopySource::Document(resolved.parent()),
                ),
                // With the materials and appearances the design gives
                // its bodies (mitcad#1921).
                (None, None) => self.design_parts_looked(
                    &source,
                    &link.path,
                    &CopySource::Document(resolved.parent()),
                ),
            },
            Err(e) => Err(e),
        };
        match parts {
            Ok((bodies, mounts, looks)) => {
                if !once {
                    messages.push(format!("{name} is updated from {}", link.path));
                } else if link.looks && self.state.link_names_wanted(&link) {
                    // Read for its bodies' names (mitcad#3623).
                    messages.push(format!("{name} takes the body names of {}", link.path));
                } else {
                    // Not when read only to record its faces' names
                    // (mitcad#3643): its materials came with it before.
                    messages.extend(linked_looks::taken_line(&name, &link, &looks, &link.path));
                }
                messages.append(&mut gone);
                updates.push((
                    component, link, new_digest, bodies, mounts, looks, given, None,
                ));
            }
            // Cancelled (P7): the document stays as it was.
            Err(ModelError::Cancelled) => return Err(ModelError::Cancelled),
            Err(e) => messages.push(format!(
                "{name}: {e}; it keeps the bodies saved with the project"
            )),
        }
        Ok(())
    }
}

/// The design of the unchanged file `text` (read from `resolved`) of the
/// plain link `link` when the link takes its sketches and construction
/// geometry on being read (mitcad#3920: made before mitcad#3800 linked
/// them, of a design that showed them already); None otherwise. A file
/// without any sketch or construction feature is not read.
fn unchanged_switch(link: &ExternalLink, text: &str, resolved: &Path) -> Option<DocState> {
    if link.references.is_some()
        || link.parts.is_some()
        || link.envelope.is_some()
        || link.board.is_some()
        || !(text.contains("\"sketch\"") || text.contains("\"construction_"))
    {
        return None;
    }
    let (source, _) = crate::file::load_state_at(text, resolved).ok()?;
    super::link_references::plain_link_switches(link, &source).then_some(source)
}

/// The user parameters of the unchanged design file `text` (read from
/// `resolved`) for a skeleton link that has not taken them (mitcad#6566);
/// None when it has none, or cannot be read, which leaves the link as it is.
fn unchanged_parameters(
    text: &str,
    resolved: &Path,
) -> Option<super::linked_parameters::ReadParameters> {
    let (source, _) = crate::file::load_state_at(text, resolved).ok()?;
    let given = super::linked_parameters::design_parameters(&source, text);
    (!given.is_empty()).then_some(given)
}

/// What [`Document::read_linked_design`] reads a linked design from: its
/// definition (or why it could not be read), the file it is followed to,
/// the digest the link takes, and whether the file is unchanged (read only
/// for the materials of a link made before them, mitcad#1923).
pub(super) struct LinkRead<'a> {
    pub component: ComponentUid,
    pub source: Result<DocState, ModelError>,
    pub resolved: &'a Path,
    pub(super) digest: String,
    pub once: bool,
}

/// Puts linked designs read again into a state (`update_links`,
/// `update_link`): each component's base feature takes the new bodies, its
/// mount frames follow the file (mitcad#525) and its link the new digest;
/// its bodies took the file's materials (mitcad#1921, mitcad#1923).
pub(super) fn apply_link_updates(
    state: &mut DocState,
    updates: Vec<LinkUpdate>,
) -> Result<(), ModelError> {
    for (component, link, digest, mut bodies, mounts, mut looks, given, references) in updates {
        super::mounts::update_linked_mounts(state, component, &mounts)?;
        let position = state.require(link.feature)?;
        let mut entry = (*state.features[position]).clone();
        // The saved bodies of chosen parts gone from the design keep what
        // they have (mitcad#2130).
        let kept: std::collections::BTreeSet<u32> = link
            .parts
            .iter()
            .flatten()
            .filter(|p| p.gone)
            .flat_map(|p| p.bodies.iter().copied())
            .collect();
        if let FeatureDef::Base(base) = &mut entry.def {
            // The whole design's bodies keep their numbers by where they
            // come from (mitcad#3800).
            if link.parts.is_none() && link.envelope.is_none() && link.board.is_none() {
                // A plain link of the design's one component that takes
                // its sketches (mitcad#3874): its bodies recorded their
                // sources in that component, the new ones through its
                // occurrence in the design.
                let top = link.tree.as_ref().and_then(|t| t.top);
                match (&references, top) {
                    (Some(_), Some(top)) => {
                        let before =
                            super::linked_numbers::through_occurrence(&base.bodies, top.occurrence);
                        super::linked_numbers::keep_source_numbers(
                            &before,
                            &mut bodies,
                            &mut looks,
                        );
                    }
                    _ => super::linked_numbers::keep_source_numbers(
                        &base.bodies,
                        &mut bodies,
                        &mut looks,
                    ),
                }
            }
            // Materials, appearances and grain directions follow the file
            // (mitcad#1921, mitcad#7659).
            super::link_parts::give_chosen_looks(
                state,
                link.feature,
                &base.bodies,
                &mut bodies,
                &looks,
                &kept,
            );
            base.bodies = bodies;
            // Linked with its sketches and construction geometry: it may
            // hold no bodies, as a fresh insert's (mitcad#3537); so also a
            // plain link that takes them (mitcad#3874).
            if references.is_some() {
                base.linked_tree = true;
            }
        }
        state.features[position] = Arc::new(entry);
        // It has the file; what the design links in turn is recorded after
        // (mitcad#8165).
        state.linked_through.remove(&component);
        // The design's purchased items (mitcad#2941) and flow data
        // (mitcad#7193) now.
        if let Some(c) = state.assembly.component_mut(component) {
            c.take_given(given);
        }
        if let Some(l) = state
            .assembly
            .component_mut(component)
            .and_then(|c| c.link.as_mut())
        {
            l.digest = digest;
            // What failed in the design now (mitcad#7658).
            l.failures.clone_from(&link.failures);
            if l.envelope.is_none() {
                l.looks = true;
                l.grain = true;
            }
            // The chosen parts with their names and body numbers now
            // (mitcad#2130).
            if let Some(parts) = &link.parts {
                l.parts = Some(
                    parts
                        .iter()
                        .map(|p| crate::assembly::LinkPart {
                            gone: false,
                            ..p.clone()
                        })
                        .collect(),
                );
            }
            // A plain link of a design's one component that takes its
            // sketches (mitcad#3874) stands for that component through
            // `references.top`, as a fresh insert's, not through a tree.
            if references.is_some() {
                l.tree = None;
            }
        }
        // The sketches and construction geometry of a design without
        // bodies, in place (mitcad#3537).
        if let Some(update) = references {
            state.apply_reference_update(component, update)?;
        }
    }
    Ok(())
}
